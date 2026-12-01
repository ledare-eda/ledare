; SPDX-FileCopyrightText: 2024 Amos Wenger
; SPDX-FileCopyrightText: Lumiary AB
; SPDX-License-Identifier: MIT

; Starlark highlights query (simplified from Python, adapted from
; arborium-starlark 2.18.2: places `(identifier) @variable` first and
; `(attribute)` before `(call)` because arborium-highlight resolves ties by last
; pattern, drops whole-statement `(load_statement)`, and highlights
; pass/break/continue).

; Identifiers (fallback; placed first because arborium-highlight resolves ties by last pattern)
(identifier) @variable

; Comments
(comment) @comment

; Strings
(string) @string

; Numbers
(integer) @number
(float) @number

; Boolean and none literals
(true) @constant.builtin
(false) @constant.builtin
(none) @constant.builtin

; Attributes (before calls so method calls win over property access)
(attribute
  attribute: (identifier) @property)

; Function definitions
(function_definition
  name: (identifier) @function.definition)

; Function calls
(call
  function: (primary_expression
    (identifier) @function.call))

(call
  function: (primary_expression
    (attribute
      attribute: (identifier) @function.call)))

; Parameters
(parameters
  (parameter
    (identifier) @variable.parameter))

(default_parameter
  name: (identifier) @variable.parameter)

(lambda_parameters
  (parameter
    (identifier) @variable.parameter))

; Keyword arguments
(keyword_argument
  name: (identifier) @variable.parameter)

; Keywords
[
  "def"
  "lambda"
] @keyword.function

[
  "if"
  "elif"
  "else"
] @keyword.conditional

[
  "for"
  "in"
] @keyword.repeat

[
  "return"
  "load"
  (pass_statement)
  (break_statement)
  (continue_statement)
] @keyword

[
  "and"
  "or"
  "not"
] @keyword.operator

; Operators
[
  "+"
  "-"
  "*"
  "**"
  "/"
  "//"
  "%"
  "|"
  "&"
  "^"
  "~"
  "<"
  ">"
  "<="
  ">="
  "=="
  "!="
  "="
  "+="
  "-="
  "*="
  "/="
  "//="
  "%="
] @operator

; Punctuation
[
  "("
  ")"
  "["
  "]"
  "{"
  "}"
] @punctuation.bracket

[
  ","
  "."
  ":"
] @punctuation.delimiter
