// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

// Compiles a textproto to its message's deterministic binary serialization,
// with protobuf's own text-format parser, naming the source file, line and
// column of what doesn't parse.
//
//   binary_proto --message=<full proto name> --source=<path in diagnostics>
//       [--allow_partial] [--allow_extensions]
//       --descriptor_set=<FileDescriptorSet> ... <textproto> <out>
//
// The descriptor sets hold the message's file and every file that it
// imports, each once at least (a proto_library's transitive descriptor
// sets); two that define one file differently are refused. A parse error is
// written to stderr as `<source>:<line>:<column>: <reason>`, lines and
// columns from 1, and the program exits 1 without writing `out`.
//
// Protobuf's C++ parser defines the format. The program adds refusals of
// its own only where the parser would otherwise write something other than
// what the text plainly says, or drop part of it, without an error:
//   - a file that isn't UTF-8, and a string field's value that isn't;
//   - a carriage return that no line feed follows, anywhere: the parser
//     takes it as part of a comment, so that a comment would swallow what
//     an editor shows as the next line;
//   - an octal escape above \377, which the parser wraps to a byte; a \U
//     escape beyond U+10FFFF, which it writes as its own text; and a lone
//     surrogate's escape, which it writes as bytes that aren't UTF-8;
//   - a number that overflows a double, or a float field's value that
//     overflows a float, which the parser writes as infinity;
//   - a singular field given twice where the parser keeps the last (a field
//     without presence first given its default);
//   - an extension (unless `--allow_extensions` is given, in which case the
//     checks reach inside it), and an Any in its expanded form
//     (`[type/Name] {...}`), which no compiled message has and these checks
//     don't reach inside;
//   - a name that its message reserves, which the parser skips with its
//     value.
// It writes a map as protobuf's C++ writes one, each key once and sorted
// (CanonicalizeMaps).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <fstream>
#include <iostream>
#include <iterator>
#include <limits>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include "absl/container/flat_hash_map.h"
#include "absl/container/flat_hash_set.h"
#include "absl/status/status.h"
#include "absl/status/statusor.h"
#include "absl/strings/match.h"
#include "absl/strings/str_cat.h"
#include "absl/strings/string_view.h"
#include "absl/strings/strip.h"
#include "google/protobuf/descriptor.h"
#include "google/protobuf/descriptor.pb.h"
#include "google/protobuf/descriptor_database.h"
#include "google/protobuf/dynamic_message.h"
#include "google/protobuf/io/coded_stream.h"
#include "google/protobuf/io/tokenizer.h"
#include "google/protobuf/io/zero_copy_stream_impl_lite.h"
#include "google/protobuf/message.h"
#include "google/protobuf/text_format.h"
#include "utf8_validity.h"

namespace {

using ::google::protobuf::DescriptorPool;
using ::google::protobuf::DescriptorProto;
using ::google::protobuf::DynamicMessageFactory;
using ::google::protobuf::FieldDescriptor;
using ::google::protobuf::FieldDescriptorProto;
using ::google::protobuf::FileDescriptorProto;
using ::google::protobuf::FileDescriptorSet;
using ::google::protobuf::Message;
using ::google::protobuf::Reflection;
using ::google::protobuf::SimpleDescriptorDatabase;
using ::google::protobuf::TextFormat;
using ::google::protobuf::io::Tokenizer;

struct Arguments {
  std::string message;
  std::string source;
  std::vector<std::string> descriptor_sets;
  bool allow_partial = false;
  bool allow_extensions = false;
  std::string textproto;
  std::string out;
};

absl::StatusOr<Arguments> ParseArguments(int argc, char** argv) {
  Arguments arguments;
  std::vector<std::string> positional;
  for (int i = 1; i < argc; ++i) {
    absl::string_view argument = argv[i];
    if (absl::ConsumePrefix(&argument, "--message=")) {
      arguments.message = std::string(argument);
    } else if (absl::ConsumePrefix(&argument, "--source=")) {
      arguments.source = std::string(argument);
    } else if (absl::ConsumePrefix(&argument, "--descriptor_set=")) {
      arguments.descriptor_sets.emplace_back(argument);
    } else if (argument == "--allow_partial") {
      arguments.allow_partial = true;
    } else if (argument == "--allow_extensions") {
      arguments.allow_extensions = true;
    } else if (absl::StartsWith(argument, "--")) {
      return absl::InvalidArgumentError(
          absl::StrCat("unknown option ", argument));
    } else {
      positional.emplace_back(argument);
    }
  }
  if (arguments.message.empty() || arguments.source.empty() ||
      arguments.descriptor_sets.empty() || positional.size() != 2) {
    return absl::InvalidArgumentError(
        "usage: binary_proto --message=<full name> --source=<path> "
        "[--allow_partial] [--allow_extensions] --descriptor_set=<file>... "
        "<textproto> <out>");
  }
  arguments.textproto = std::move(positional[0]);
  arguments.out = std::move(positional[1]);
  return arguments;
}

absl::StatusOr<std::string> ReadFile(const std::string& path) {
  std::ifstream file(path, std::ios::binary);
  if (!file) {
    return absl::NotFoundError(absl::StrCat("can't read ", path));
  }
  return std::string(std::istreambuf_iterator<char>(file),
                     std::istreambuf_iterator<char>());
}

// Clears the names that `message` and its nested messages reserve, which
// protobuf's C++ text-format parser would otherwise skip with their values,
// so that it refuses them as fields that the message doesn't have. The
// binary serialization doesn't depend on them.
void ForgetReservedNames(DescriptorProto& message) {
  message.clear_reserved_name();
  for (DescriptorProto& nested : *message.mutable_nested_type()) {
    ForgetReservedNames(nested);
  }
}

void CollectMessageSets(const DescriptorProto& message,
                        absl::string_view prefix,
                        absl::flat_hash_set<std::string>& message_sets) {
  const std::string full_name = prefix.empty()
                                    ? message.name()
                                    : absl::StrCat(prefix, ".", message.name());
  if (message.has_options() && message.options().message_set_wire_format()) {
    message_sets.insert(full_name);
  }
  for (const DescriptorProto& nested : message.nested_type()) {
    CollectMessageSets(nested, full_name, message_sets);
  }
}

bool IsMessageSetExtension(
    const FieldDescriptorProto& ext,
    const absl::flat_hash_set<std::string>& message_sets) {
  return message_sets.contains(absl::StripPrefix(ext.extendee(), "."));
}

void ShadowField(FieldDescriptorProto& field) {
  field.set_label(FieldDescriptorProto::LABEL_REPEATED);
  field.clear_oneof_index();
  field.clear_proto3_optional();
  field.clear_default_value();
  if (field.has_options() && field.options().has_features()) {
    field.mutable_options()->mutable_features()->clear_field_presence();
  }
  if (field.type() == FieldDescriptorProto::TYPE_FLOAT) {
    field.set_type(FieldDescriptorProto::TYPE_DOUBLE);
  }
}

// `message` of the shadow pool (`ShadowFile`): each declared field and
// non-MessageSet extension repeated, so that a field given twice is two values
// where the parser kept one, and a float a double, so that its value before it
// was narrowed is there. `message_set_wire_format` and extensions of
// MessageSets stay untouched so `extensions 4 to max` and `[pkg.Type]`
// text-format spelling remain valid in the shadow pool.
void ShadowMessage(DescriptorProto& message,
                   const absl::flat_hash_set<std::string>& message_sets) {
  if (message.has_options()) {
    message.mutable_options()->clear_map_entry();
  }
  message.clear_oneof_decl();
  for (FieldDescriptorProto& field : *message.mutable_field()) {
    ShadowField(field);
  }
  for (FieldDescriptorProto& ext : *message.mutable_extension()) {
    if (!IsMessageSetExtension(ext, message_sets)) {
      ShadowField(ext);
    }
  }
  for (DescriptorProto& nested : *message.mutable_nested_type()) {
    ShadowMessage(nested, message_sets);
  }
}

// `file` of the shadow pool, which the text is parsed by a second time to
// see what the first parse kept silently (`CheckShadow`). Any is left as it
// is, as the parser expands it by its fields.
FileDescriptorProto ShadowFile(
    FileDescriptorProto file,
    const absl::flat_hash_set<std::string>& message_sets) {
  if (file.name() == "google/protobuf/any.proto") {
    return file;
  }
  for (DescriptorProto& message : *file.mutable_message_type()) {
    ShadowMessage(message, message_sets);
  }
  for (FieldDescriptorProto& ext : *file.mutable_extension()) {
    if (!IsMessageSetExtension(ext, message_sets)) {
      ShadowField(ext);
    }
  }
  return file;
}

// The descriptor sets' files, each once, without their reserved names, in
// `database` and as the shadow pool has them in `shadow`. A file that two
// sets define differently is refused.
absl::Status AddDescriptorSets(const std::vector<std::string>& paths,
                               SimpleDescriptorDatabase& database,
                               SimpleDescriptorDatabase& shadow) {
  absl::flat_hash_map<std::string, std::string> added;
  absl::flat_hash_set<std::string> message_sets;
  std::vector<std::pair<std::string, FileDescriptorProto>> files;
  for (const std::string& path : paths) {
    absl::StatusOr<std::string> bytes = ReadFile(path);
    if (!bytes.ok()) {
      return bytes.status();
    }
    FileDescriptorSet set;
    if (!set.ParseFromString(*bytes)) {
      return absl::InvalidArgumentError(
          absl::StrCat(path, " isn't a FileDescriptorSet"));
    }
    for (FileDescriptorProto& file : *set.mutable_file()) {
      std::string defined = file.SerializeAsString();
      auto [found, inserted] = added.try_emplace(file.name(), defined);
      if (!inserted) {
        if (found->second != defined) {
          return absl::InvalidArgumentError(
              absl::StrCat(path, " defines ", file.name(),
                           " differently from an earlier descriptor set"));
        }
        continue;
      }
      for (DescriptorProto& message : *file.mutable_message_type()) {
        ForgetReservedNames(message);
        CollectMessageSets(message, file.package(), message_sets);
      }
      if (!database.Add(file)) {
        return absl::InvalidArgumentError(
            absl::StrCat(path, ": can't add ", file.name()));
      }
      files.emplace_back(path, std::move(file));
    }
  }
  for (auto& [path, file] : files) {
    const std::string name = file.name();
    if (!shadow.Add(ShadowFile(std::move(file), message_sets))) {
      return absl::InvalidArgumentError(
          absl::StrCat(path, ": can't add ", name));
    }
  }
  return absl::OkStatus();
}

// Where a diagnostic points, `<source>:<line>:<column>`, from 1, of the
// parser's positions from 0; the source alone where there is no line.
std::string Where(absl::string_view source, int line, int column) {
  if (line < 0) {
    return std::string(source);
  }
  return absl::StrCat(source, ":", line + 1, ":", column + 1);
}

// Writes a refusal, `<source>:<line>:<column>: <reason>`, and returns
// false.
bool Refuse(absl::string_view source, int line, int column,
            absl::string_view reason) {
  std::cerr << Where(source, line, column) << ": " << reason << "\n";
  return false;
}

class Diagnostics : public google::protobuf::io::ErrorCollector {
 public:
  explicit Diagnostics(absl::string_view source) : source_(source) {}

  void RecordError(int line, google::protobuf::io::ColumnNumber column,
                   absl::string_view message) override {
    Refuse(source_, line, column, message);
  }

 private:
  std::string source_;
};

// Ignores the tokenizer's errors in `CheckTokens`, which the parse reports.
class Silent : public google::protobuf::io::ErrorCollector {
 public:
  void RecordError(int, google::protobuf::io::ColumnNumber,
                   absl::string_view) override {}
};

// The line and column, from 0, of `offset` in `text`, columns in bytes.
std::pair<int, int> Position(absl::string_view text, size_t offset) {
  int line = 0;
  size_t start = 0;
  for (size_t i = 0; i < offset; ++i) {
    if (text[i] == '\n') {
      ++line;
      start = i + 1;
    }
  }
  return {line, static_cast<int>(offset - start)};
}

// Whether every carriage return in `text` is followed by a line feed. The
// parser ends a comment only at a line feed, so that a carriage return
// alone, which an editor shows as a line's end, would make the rest of the
// line part of the comment before it; one rule refuses one anywhere.
bool CheckLineEnds(absl::string_view text, absl::string_view source) {
  for (size_t i = 0; i < text.size(); ++i) {
    if (text[i] == '\r' && (i + 1 == text.size() || text[i + 1] != '\n')) {
      const auto [line, column] = Position(text, i);
      return Refuse(source, line, column,
                    "A carriage return without a line feed.");
    }
  }
  return true;
}

bool IsOctal(char c) { return '0' <= c && c <= '7'; }

// The `count` hex digits of `text` from `at`, if there are as many.
bool ReadHex(absl::string_view text, size_t at, int count, uint32_t* value) {
  if (at + count > text.size()) {
    return false;
  }
  *value = 0;
  for (int i = 0; i < count; ++i) {
    const char c = text[at + i];
    int digit;
    if ('0' <= c && c <= '9') {
      digit = c - '0';
    } else if ('a' <= c && c <= 'f') {
      digit = c - 'a' + 10;
    } else if ('A' <= c && c <= 'F') {
      digit = c - 'A' + 10;
    } else {
      return false;
    }
    *value = *value * 16 + digit;
  }
  return true;
}

bool IsHeadSurrogate(uint32_t code) { return 0xd800 <= code && code < 0xdc00; }
bool IsTrailSurrogate(uint32_t code) { return 0xdc00 <= code && code < 0xe000; }

// Whether the escapes of `token`, a string literal, mean what the parser
// writes of them (Tokenizer::ParseStringAppend): an octal escape is at
// most \377, which it would wrap to a byte; a \U escape at most U+10FFFF,
// which it would write as its own text; and a surrogate's escape is a head
// followed by a trail's \u, which it joins, and not one alone, which it
// would write as bytes that aren't UTF-8. An escape that doesn't scan is
// the tokenizer's error.
bool CheckEscapes(const Tokenizer::Token& token, absl::string_view source) {
  const absl::string_view text = token.text;
  auto refuse = [&](size_t at, size_t end, absl::string_view reason) {
    return Refuse(
        source, token.line, token.column + static_cast<int>(at),
        absl::StrCat("The escape ", text.substr(at, end - at), " ", reason));
  };
  for (size_t i = 1; i + 1 < text.size(); ++i) {
    if (text[i] != '\\') {
      continue;
    }
    const size_t at = i;
    const char kind = text[++i];
    if (IsOctal(kind)) {
      int value = kind - '0';
      for (int more = 0;
           more < 2 && i + 1 < text.size() && IsOctal(text[i + 1]); ++more) {
        value = value * 8 + (text[++i] - '0');
      }
      if (value > 0377) {
        return refuse(at, i + 1, "is above \\377, the largest byte.");
      }
    } else if (kind == 'u' || kind == 'U') {
      const int count = kind == 'u' ? 4 : 8;
      uint32_t code;
      if (!ReadHex(text, i + 1, count, &code)) {
        continue;
      }
      i += count;
      if (code > 0x10ffff) {
        return refuse(at, i + 1, "is beyond U+10FFFF, the last code point.");
      }
      uint32_t trail;
      if (IsHeadSurrogate(code) && i + 6 < text.size() && text[i + 1] == '\\' &&
          text[i + 2] == 'u' && ReadHex(text, i + 3, 4, &trail) &&
          IsTrailSurrogate(trail)) {
        i += 6;
      } else if (IsHeadSurrogate(code) || IsTrailSurrogate(code)) {
        return refuse(at, i + 1, "is a surrogate without its pair.");
      }
    }
  }
  return true;
}

// Whether `token`, a number, is within a double's range, as the parser
// reads a number for a double or float field: past it, the parser writes
// infinity. A decimal integer within a uint64 is read as one.
bool CheckNumber(const Tokenizer::Token& token, absl::string_view source) {
  const std::string& text = token.text;
  if (token.type == Tokenizer::TYPE_INTEGER) {
    uint64_t value;
    if ((text.size() > 1 && text[0] == '0') ||
        Tokenizer::ParseInteger(text, std::numeric_limits<uint64_t>::max(),
                                &value)) {
      return true;
    }
  }
  double value;
  if (Tokenizer::TryParseFloat(text, &value) && std::isinf(value)) {
    return Refuse(
        source, token.line, token.column,
        absl::StrCat("The number ", text, " is beyond the range of a double."));
  }
  return true;
}

// Whether the tokens of `text`, as the parser's tokenizer reads them,
// hold no escape and no number that the parser would write as something
// else without an error (`CheckEscapes`, `CheckNumber`); the tokens, in
// `tokens`, which place a value (`ValueLocation`).
bool CheckTokens(const std::string& text, absl::string_view source,
                 std::vector<Tokenizer::Token>& tokens) {
  google::protobuf::io::ArrayInputStream input(text.data(),
                                               static_cast<int>(text.size()));
  Silent silent;
  Tokenizer tokenizer(&input, &silent);
  // As TextFormat's parser sets its tokenizer.
  tokenizer.set_allow_f_after_float(true);
  tokenizer.set_comment_style(Tokenizer::SH_COMMENT_STYLE);
  while (tokenizer.Next()) {
    const Tokenizer::Token& token = tokenizer.current();
    tokens.push_back(token);
    if (token.type == Tokenizer::TYPE_STRING) {
      if (!CheckEscapes(token, source)) {
        return false;
      }
    } else if (token.type == Tokenizer::TYPE_INTEGER ||
               token.type == Tokenizer::TYPE_FLOAT) {
      if (!CheckNumber(token, source)) {
        return false;
      }
    }
  }
  return true;
}

std::string FieldDisplayName(const FieldDescriptor* field) {
  if (field->is_extension()) {
    return absl::StrCat("[", field->full_name(), "]");
  }
  return std::string(field->name());
}

// Records any `google.protobuf.Any` message that the text-format parser
// expands from `[url/Type] {...}` syntax, including when an explicit empty
// `type_url: ""` precedes the expansion (where protobuf's singular
// `GetFieldLocation` returns only the first occurrence).
class ExpandedAnyRecorder : public TextFormat::Finder {
 public:
  const google::protobuf::Descriptor* FindAnyType(
      const Message& message, const std::string& prefix,
      const std::string& name) const override {
    expanded_.insert(&message);
    return TextFormat::Finder::FindAnyType(message, prefix, name);
  }

  bool Contains(const Message& message) const {
    return expanded_.contains(&message);
  }

  bool Empty() const { return expanded_.empty(); }

 private:
  mutable absl::flat_hash_set<const Message*> expanded_;
};

// Starting location of `field` (occurrence `index`, or `-1` for a singular
// field) in `tree`, or an empty location when absent.
TextFormat::ParseLocation FieldStart(const TextFormat::ParseInfoTree* tree,
                                     const FieldDescriptor* field, int index) {
  if (tree == nullptr) {
    return TextFormat::ParseLocation();
  }
  const absl::StatusOr<TextFormat::FieldLocation> loc =
      index < 0 ? tree->GetFieldLocation(field)
                : tree->GetFieldLocation(field, static_cast<uint32_t>(index));
  return loc.ok() ? loc->full.start : TextFormat::ParseLocation();
}

// Whether each string field's value in `message` is UTF-8, as the format
// requires, naming the first that isn't, at the position that `tree` gives
// (the parse's), or at `where` within a map's entry, whose order in the
// message need not be the text's.
bool CheckStrings(const Message& message, const TextFormat::ParseInfoTree* tree,
                  absl::string_view source, int line, int column) {
  const Reflection* reflection = message.GetReflection();
  std::vector<const FieldDescriptor*> fields;
  reflection->ListFields(message, &fields);
  for (const FieldDescriptor* field : fields) {
    const bool in_map = tree == nullptr;
    const int count =
        field->is_repeated() ? reflection->FieldSize(message, field) : 1;
    for (int index = 0; index < count; ++index) {
      const int at = field->is_repeated() ? index : -1;
      int field_line = line;
      int field_column = column;
      if (!in_map) {
        const TextFormat::ParseLocation location =
            FieldStart(tree, field, field->is_map() ? 0 : at);
        field_line = location.line;
        field_column = location.column;
      }
      if (field->type() == FieldDescriptor::TYPE_STRING) {
        const std::string value =
            field->is_repeated()
                ? reflection->GetRepeatedString(message, field, index)
                : reflection->GetString(message, field);
        if (!utf8_range::IsStructurallyValid(value)) {
          std::cerr << Where(source, field_line, field_column)
                    << ": String field \"" << FieldDisplayName(field)
                    << "\" holds invalid UTF-8.\n";
          return false;
        }
      } else if (field->cpp_type() == FieldDescriptor::CPPTYPE_MESSAGE) {
        const Message& nested =
            field->is_repeated()
                ? reflection->GetRepeatedMessage(message, field, index)
                : reflection->GetMessage(message, field);
        const TextFormat::ParseInfoTree* nested_tree =
            in_map || field->is_map() ? nullptr
                                      : tree->GetTreeForNested(field, at);
        if (!CheckStrings(nested, nested_tree, source, field_line,
                          field_column)) {
          return false;
        }
      }
    }
  }
  return true;
}

// The value `index` of `field`'s token among `tokens`, the text's, as
// `tree`, the parse's places, places each time that the text gives the
// field (from its name, a list's values one after another); its number,
// after a minus. The place of none where the text doesn't give it.
TextFormat::ParseLocation ValueLocation(
    const std::vector<Tokenizer::Token>& tokens,
    const TextFormat::ParseInfoTree* tree, const FieldDescriptor* field,
    int index) {
  const auto place = [&](size_t at) {
    if (at < tokens.size() && tokens[at].text == "-") {
      ++at;
    }
    TextFormat::ParseLocation location;
    if (at < tokens.size()) {
      location.line = tokens[at].line;
      location.column = tokens[at].column;
    }
    return location;
  };
  for (int given = 0; tree != nullptr; ++given) {
    const TextFormat::ParseLocation start = FieldStart(tree, field, given);
    if (start.line < 0) {
      break;
    }
    size_t at = 0;
    while (at < tokens.size() && (tokens[at].line != start.line ||
                                  tokens[at].column != start.column)) {
      ++at;
    }
    // The name (a single identifier, or `[full.extension.name]`), and a colon.
    if (at < tokens.size() && tokens[at].text == "[") {
      while (at < tokens.size() && tokens[at].text != "]") {
        ++at;
      }
    }
    if (at < tokens.size()) {
      ++at;
    }
    if (at < tokens.size() && tokens[at].text == ":") {
      ++at;
    }
    if (at >= tokens.size() || tokens[at].text != "[") {
      if (index == 0) {
        return place(at);
      }
      --index;
      continue;
    }
    // A list: its values start after "[" and after each "," outside the
    // messages that it holds.
    int depth = 0;
    size_t value = at + 1;
    for (++at; at < tokens.size(); ++at) {
      const std::string& text = tokens[at].text;
      if (depth == 0 && (text == "," || text == "]")) {
        // An empty list, "[]", holds no value.
        if (value != at) {
          if (index == 0) {
            return place(value);
          }
          --index;
        }
        if (text == "]") {
          break;
        }
        value = at + 1;
      } else if (text == "{" || text == "<") {
        ++depth;
      } else if (text == "}" || text == ">") {
        --depth;
      }
    }
  }
  return TextFormat::ParseLocation();
}

// Whether a float's value in the message is infinite only where the text
// said so: `read`, the double that the parser read before it narrowed it,
// as the shadow holds it, is too.
bool FloatHolds(float value, double read) {
  return !std::isinf(value) || std::isinf(read);
}

// Whether `message`, as the parser read the text, holds all that the text
// says, by `shadow`, the same text read by the shadow pool's descriptors
// (`ShadowFile`), whose places `tree` holds, which `tokens`, the text's,
// make a value's: no singular field is given twice, which the parser takes
// for a field without presence whose first value is its default, keeping
// the last; and no float overflows (`FloatHolds`). Covers both declared
// fields and extensions.
bool CheckShadow(const Message& message, const Message& shadow,
                 const TextFormat::ParseInfoTree* tree,
                 const std::vector<Tokenizer::Token>& tokens,
                 absl::string_view source) {
  const Reflection* reflection = message.GetReflection();
  const Reflection* shadow_reflection = shadow.GetReflection();
  const google::protobuf::Descriptor* descriptor = message.GetDescriptor();
  if (descriptor->full_name() == "google.protobuf.Any") {
    return true;  // Any's, which the shadow leaves as it is.
  }
  std::vector<const FieldDescriptor*> shadow_fields;
  shadow_reflection->ListFields(shadow, &shadow_fields);
  for (const FieldDescriptor* shadow_field : shadow_fields) {
    const FieldDescriptor* field =
        shadow_field->is_extension()
            ? descriptor->file()->pool()->FindExtensionByNumber(
                  descriptor, shadow_field->number())
            : descriptor->FindFieldByNumber(shadow_field->number());
    if (field == nullptr) {
      std::cerr << "binary_proto: the shadow parse found unknown field "
                << shadow_field->full_name() << "\n";
      return false;
    }
    if (!shadow_field->is_repeated()) {
      // Singular shadow field: a MessageSet extension kept optional to preserve
      // MessageSet wire format and `[pkg.Type]` text-format spelling. It is
      // always an explicit-presence message extension, so duplicates are
      // already refused by Parse; recurse into its nested message so float
      // overflow and nested duplicates are still checked.
      if (field->cpp_type() == FieldDescriptor::CPPTYPE_MESSAGE) {
        const Message& nested = reflection->GetMessage(message, field);
        const Message& shadow_nested =
            shadow_reflection->GetMessage(shadow, shadow_field);
        const TextFormat::ParseInfoTree* nested_tree =
            tree == nullptr ? nullptr
                            : tree->GetTreeForNested(shadow_field, -1);
        if (!CheckShadow(nested, shadow_nested, nested_tree, tokens, source)) {
          return false;
        }
      }
      continue;
    }
    const int count = shadow_reflection->FieldSize(shadow, shadow_field);
    if (count == 0) {
      continue;
    }
    if (!field->is_repeated() && count > 1) {
      // The second time that the text gives it, at its name.
      const TextFormat::ParseLocation at = FieldStart(tree, shadow_field, 1);
      return Refuse(
          source, at.line, at.column,
          absl::StrCat("Non-repeated field \"", FieldDisplayName(field),
                       "\" is specified multiple times."));
    }
    if (field->is_repeated() &&
        reflection->FieldSize(message, field) != count) {
      std::cerr << "binary_proto: the shadow parse read " << count
                << " values of " << field->full_name() << ", the parse "
                << reflection->FieldSize(message, field) << "\n";
      return false;
    }
    for (int index = 0; index < count; ++index) {
      if (field->type() == FieldDescriptor::TYPE_FLOAT) {
        const float value =
            field->is_repeated()
                ? reflection->GetRepeatedFloat(message, field, index)
                : reflection->GetFloat(message, field);
        const double read =
            shadow_reflection->GetRepeatedDouble(shadow, shadow_field, index);
        if (!FloatHolds(value, read)) {
          // Its place sought only now: the search reads the text's tokens
          // from their start, which every value of a long file may not.
          const TextFormat::ParseLocation at =
              ValueLocation(tokens, tree, shadow_field, index);
          return Refuse(source, at.line, at.column,
                        absl::StrCat("The value of float field \"",
                                     FieldDisplayName(field),
                                     "\" is beyond a float's range."));
        }
      } else if (field->cpp_type() == FieldDescriptor::CPPTYPE_MESSAGE) {
        const Message& nested =
            field->is_repeated()
                ? reflection->GetRepeatedMessage(message, field, index)
                : reflection->GetMessage(message, field);
        const Message& shadow_nested =
            shadow_reflection->GetRepeatedMessage(shadow, shadow_field, index);
        const TextFormat::ParseInfoTree* nested_tree =
            tree == nullptr ? nullptr
                            : tree->GetTreeForNested(shadow_field, index);
        if (!CheckShadow(nested, shadow_nested, nested_tree, tokens, source)) {
          return false;
        }
      }
    }
  }
  return true;
}

// Whether `message`, whose places `tree` holds, sets no extension (unless
// `allow_extensions` is true) and holds no Any in its expanded form
// (`[type/Name] {...}`), recorded by `expanded_anys` during parsing: no
// compiled message has an expanded Any, and the checks after the parse
// (`CheckStrings`, `CheckShadow`) don't reach inside one. An Any by its
// fields, `type_url` and `value`, is bytes, and taken.
bool CheckConstructs(const Message& message,
                     const TextFormat::ParseInfoTree* tree,
                     const ExpandedAnyRecorder& expanded_anys,
                     const std::vector<Tokenizer::Token>& tokens,
                     absl::string_view source, bool allow_extensions) {
  if (expanded_anys.Contains(message)) {
    TextFormat::ParseLocation at;
    if (tree != nullptr) {
      const FieldDescriptor* type_url =
          message.GetDescriptor()->FindFieldByName("type_url");
      if (type_url != nullptr) {
        const absl::StatusOr<TextFormat::FieldLocation> loc =
            tree->GetFieldLocation(type_url);
        if (loc.ok() && loc->name.start.line >= 0) {
          if (!loc->values.empty() &&
              loc->name.start.line == loc->values[0].start.line &&
              loc->name.start.column == loc->values[0].start.column) {
            at = loc->full.start;
          } else {
            // An explicit empty `type_url: ""` preceded `[url/Type]`, so
            // `GetFieldLocation` returned that first occurrence; locate the
            // `[` token that follows it inside this `Any`.
            for (const Tokenizer::Token& token : tokens) {
              if ((token.line > loc->full.end.line ||
                   (token.line == loc->full.end.line &&
                    token.column >= loc->full.end.column)) &&
                  token.text == "[") {
                at.line = token.line;
                at.column = token.column;
                break;
              }
            }
          }
        }
      }
    }
    return Refuse(source, at.line, at.column,
                  "The build's compiler takes no Any in its expanded form: "
                  "no compiled message has one, and its checks don't reach "
                  "inside one. Give its type_url and value.");
  }
  if (tree == nullptr) {
    return true;
  }
  const Reflection* reflection = message.GetReflection();
  std::vector<const FieldDescriptor*> fields;
  reflection->ListFields(message, &fields);
  for (const FieldDescriptor* field : fields) {
    if (field->is_extension() && !allow_extensions) {
      const TextFormat::ParseLocation at =
          FieldStart(tree, field, field->is_repeated() ? 0 : -1);
      return Refuse(source, at.line, at.column,
                    absl::StrCat("The build's compiler takes no extension, as "
                                 "[",
                                 field->full_name(),
                                 "]: no compiled message has one, and its "
                                 "checks don't reach inside one."));
    }
    if (field->cpp_type() != FieldDescriptor::CPPTYPE_MESSAGE) {
      continue;
    }
    const int count =
        field->is_repeated() ? reflection->FieldSize(message, field) : 1;
    for (int index = 0; index < count; ++index) {
      const int at = field->is_repeated() ? index : -1;
      const Message& nested =
          field->is_repeated()
              ? reflection->GetRepeatedMessage(message, field, index)
              : reflection->GetMessage(message, field);
      if (!CheckConstructs(nested, tree->GetTreeForNested(field, at),
                           expanded_anys, tokens, source, allow_extensions)) {
        return false;
      }
    }
  }
  return true;
}

// Whether map entry `a`'s key orders before `b`'s, as a map's keys sort:
// numbers by value, false before true, strings by their bytes.
bool KeyBefore(const Message& a, const Message& b) {
  const FieldDescriptor* key = a.GetDescriptor()->map_key();
  const Reflection* reflection = a.GetReflection();
  switch (key->cpp_type()) {
    case FieldDescriptor::CPPTYPE_INT32:
      return reflection->GetInt32(a, key) < reflection->GetInt32(b, key);
    case FieldDescriptor::CPPTYPE_INT64:
      return reflection->GetInt64(a, key) < reflection->GetInt64(b, key);
    case FieldDescriptor::CPPTYPE_UINT32:
      return reflection->GetUInt32(a, key) < reflection->GetUInt32(b, key);
    case FieldDescriptor::CPPTYPE_UINT64:
      return reflection->GetUInt64(a, key) < reflection->GetUInt64(b, key);
    case FieldDescriptor::CPPTYPE_BOOL:
      return !reflection->GetBool(a, key) && reflection->GetBool(b, key);
    case FieldDescriptor::CPPTYPE_STRING:
      return reflection->GetString(a, key) < reflection->GetString(b, key);
    default:
      return false;
  }
}

// Each map of `message` and of the messages that it holds as the map that
// it means: each key once, with the value of its last entry, as the format
// keeps it, and sorted by the keys, as deterministic serialization writes a
// map. The text parser fills a map through reflection as the list of its
// entries, in the text's order and with a key as often as the text gives
// it, and serialization writes that list as it is, deterministic or not:
// wire_format.cc's InternalSerializeField sorts a map's keys only where its
// map is valid, which no public API of reflection makes it.
void CanonicalizeMaps(Message& message) {
  const Reflection* reflection = message.GetReflection();
  std::vector<const FieldDescriptor*> fields;
  reflection->ListFields(message, &fields);
  for (const FieldDescriptor* field : fields) {
    if (field->cpp_type() != FieldDescriptor::CPPTYPE_MESSAGE) {
      continue;
    }
    if (field->is_map()) {
      std::vector<std::unique_ptr<Message>> entries;
      while (reflection->FieldSize(message, field) > 0) {
        entries.emplace_back(reflection->ReleaseLast(&message, field));
      }
      // Released from the last; a stable sort of them keeps, of each key,
      // the last entry first.
      std::stable_sort(
          entries.begin(), entries.end(),
          [](const std::unique_ptr<Message>& a,
             const std::unique_ptr<Message>& b) { return KeyBefore(*a, *b); });
      const Message* previous = nullptr;
      for (std::unique_ptr<Message>& entry : entries) {
        if (previous != nullptr && !KeyBefore(*previous, *entry)) {
          continue;
        }
        previous = entry.get();
        reflection->AddAllocatedMessage(&message, field, entry.release());
      }
    }
    if (field->is_repeated()) {
      for (int i = 0; i < reflection->FieldSize(message, field); ++i) {
        CanonicalizeMaps(
            *reflection->MutableRepeatedMessage(&message, field, i));
      }
    } else {
      CanonicalizeMaps(*reflection->MutableMessage(&message, field));
    }
  }
}

// Parses `text` into a new message of `descriptor`'s, its places in `tree`,
// its errors written as `source`'s; null where it doesn't parse. When
// `allow_partial` is true, missing required fields are accepted (for partial
// overlay textprotos).
std::unique_ptr<Message> Parse(const google::protobuf::Descriptor* descriptor,
                               DynamicMessageFactory& factory,
                               const std::string& text,
                               TextFormat::ParseInfoTree& tree,
                               absl::string_view source, bool allow_partial,
                               const TextFormat::Finder* finder = nullptr) {
  std::unique_ptr<Message> message(factory.GetPrototype(descriptor)->New());
  Diagnostics diagnostics(source);
  TextFormat::Parser parser;
  parser.RecordErrorsTo(&diagnostics);
  parser.WriteLocationsTo(&tree);
  parser.AllowPartialMessage(allow_partial);
  if (finder != nullptr) {
    parser.SetFinder(finder);
  }
  if (!parser.ParseFromString(text, message.get())) {
    return nullptr;
  }
  return message;
}

// Writes `bytes` to `path`, by a file beside it that it renames, so that
// `path` is whole or not there; what it wrote is removed where it fails.
bool Write(const std::string& path, const std::string& bytes) {
  const std::string partial = path + ".partial";
  std::ofstream out(partial, std::ios::binary | std::ios::trunc);
  out.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
  out.close();
  if (!out || std::rename(partial.c_str(), path.c_str()) != 0) {
    std::remove(partial.c_str());
    std::cerr << "binary_proto: can't write " << path << "\n";
    return false;
  }
  return true;
}

int Compile(const Arguments& arguments) {
  SimpleDescriptorDatabase database;
  SimpleDescriptorDatabase shadow_database;
  if (absl::Status added = AddDescriptorSets(arguments.descriptor_sets,
                                             database, shadow_database);
      !added.ok()) {
    std::cerr << "binary_proto: " << added.message() << "\n";
    return 1;
  }
  const DescriptorPool pool(&database);
  const google::protobuf::Descriptor* descriptor =
      pool.FindMessageTypeByName(arguments.message);
  if (descriptor == nullptr) {
    std::cerr << "binary_proto: no message " << arguments.message
              << " in the descriptor sets\n";
    return 1;
  }
  const DescriptorPool shadow_pool(&shadow_database);
  const google::protobuf::Descriptor* shadow_descriptor =
      shadow_pool.FindMessageTypeByName(arguments.message);
  if (shadow_descriptor == nullptr) {
    std::cerr << "binary_proto: can't build the shadow of " << arguments.message
              << "\n";
    return 1;
  }

  absl::StatusOr<std::string> text = ReadFile(arguments.textproto);
  if (!text.ok()) {
    std::cerr << "binary_proto: " << text.status().message() << "\n";
    return 1;
  }
  const absl::string_view source = arguments.source;
  if (const size_t valid = utf8_range::SpanStructurallyValid(*text);
      valid != text->size()) {
    const auto [line, column] = Position(*text, valid);
    Refuse(source, line, column, "The file isn't UTF-8.");
    return 1;
  }
  std::vector<Tokenizer::Token> tokens;
  if (!CheckLineEnds(*text, source) || !CheckTokens(*text, source, tokens)) {
    return 1;
  }
  DynamicMessageFactory factory(&pool);
  TextFormat::ParseInfoTree tree;
  ExpandedAnyRecorder expanded_anys;
  std::unique_ptr<Message> message =
      Parse(descriptor, factory, *text, tree, source, arguments.allow_partial,
            &expanded_anys);
  if (message == nullptr ||
      !CheckConstructs(*message, &tree, expanded_anys, tokens, source,
                       arguments.allow_extensions) ||
      (!expanded_anys.Empty() &&
       !Refuse(source, -1, -1,
               "The build's compiler takes no Any in its expanded form: "
               "no compiled message has one, and its checks don't reach "
               "inside one. Give its type_url and value.")) ||
      !CheckStrings(*message, &tree, source, -1, 0)) {
    return 1;
  }
  DynamicMessageFactory shadow_factory(&shadow_pool);
  TextFormat::ParseInfoTree shadow_tree;
  std::unique_ptr<Message> shadow =
      Parse(shadow_descriptor, shadow_factory, *text, shadow_tree, source,
            arguments.allow_partial);
  if (shadow == nullptr) {
    std::cerr << "binary_proto: the shadow of " << arguments.message
              << " doesn't parse the text\n";
    return 1;
  }
  if (!CheckShadow(*message, *shadow, &shadow_tree, tokens, source)) {
    return 1;
  }

  CanonicalizeMaps(*message);
  std::string bytes;
  {
    google::protobuf::io::StringOutputStream stream(&bytes);
    google::protobuf::io::CodedOutputStream coded(&stream);
    coded.SetSerializationDeterministic(true);
    const bool serialized = arguments.allow_partial
                                ? message->SerializePartialToCodedStream(&coded)
                                : message->SerializeToCodedStream(&coded);
    if (!serialized) {
      std::cerr << "binary_proto: can't serialize " << arguments.message
                << "\n";
      return 1;
    }
  }
  return Write(arguments.out, bytes) ? 0 : 1;
}

}  // namespace

int main(int argc, char** argv) {
  absl::StatusOr<Arguments> arguments = ParseArguments(argc, argv);
  if (!arguments.ok()) {
    std::cerr << "binary_proto: " << arguments.status().message() << "\n";
    return 2;
  }
  return Compile(*arguments);
}
