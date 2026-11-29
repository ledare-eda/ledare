// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// For the crate `cpsat`'s tests alone (cpsat_tests.rs): every form of the
// global operator new and delete replaced, the scalar and array ones, aligned
// or not, throwing or nothrow, so that a test can make every allocation of the
// solver's C++ through them fail while it calls the C ABI, which must catch
// what that raises (cpsat_c.h): the throwing forms raise std::bad_alloc, and
// the nothrow forms give null. Rust's own allocations don't go through
// operator new, so the test itself goes on allocating.

#include <atomic>
#include <cstddef>
#include <cstdlib>
#include <new>

namespace {

// Whether every allocation through operator new fails.
std::atomic<bool> failing{false};

// `size` bytes at `alignment`, or null where allocations are failing or none
// is left.
void* Found(std::size_t size, std::size_t alignment) {
  if (failing.load()) {
    return nullptr;
  }
  if (size == 0) {
    size = 1;
  }
  if (alignment <= alignof(std::max_align_t)) {
    return std::malloc(size);
  }
  // aligned_alloc takes a size that is a multiple of the alignment.
  return std::aligned_alloc(alignment,
                            (size + alignment - 1) / alignment * alignment);
}

void* Allocated(std::size_t size, std::size_t alignment) {
  if (void* found = Found(size, alignment)) {
    return found;
  }
  throw std::bad_alloc();
}

constexpr std::size_t kDefault = alignof(std::max_align_t);

}  // namespace

extern "C" void LedareCpsatTestingFailAllocations(bool fail) {
  failing.store(fail);
}

void* operator new(std::size_t size) { return Allocated(size, kDefault); }

void* operator new[](std::size_t size) { return Allocated(size, kDefault); }

void* operator new(std::size_t size, const std::nothrow_t& /*tag*/) noexcept {
  return Found(size, kDefault);
}

void* operator new[](std::size_t size, const std::nothrow_t& /*tag*/) noexcept {
  return Found(size, kDefault);
}

void* operator new(std::size_t size, std::align_val_t alignment) {
  return Allocated(size, static_cast<std::size_t>(alignment));
}

void* operator new[](std::size_t size, std::align_val_t alignment) {
  return Allocated(size, static_cast<std::size_t>(alignment));
}

void* operator new(std::size_t size, std::align_val_t alignment,
                   const std::nothrow_t& /*tag*/) noexcept {
  return Found(size, static_cast<std::size_t>(alignment));
}

void* operator new[](std::size_t size, std::align_val_t alignment,
                     const std::nothrow_t& /*tag*/) noexcept {
  return Found(size, static_cast<std::size_t>(alignment));
}

void operator delete(void* pointer) noexcept { std::free(pointer); }

void operator delete[](void* pointer) noexcept { std::free(pointer); }

void operator delete(void* pointer, std::size_t /*size*/) noexcept {
  std::free(pointer);
}

void operator delete[](void* pointer, std::size_t /*size*/) noexcept {
  std::free(pointer);
}

void operator delete(void* pointer, const std::nothrow_t& /*tag*/) noexcept {
  std::free(pointer);
}

void operator delete[](void* pointer, const std::nothrow_t& /*tag*/) noexcept {
  std::free(pointer);
}

void operator delete(void* pointer, std::align_val_t /*alignment*/) noexcept {
  std::free(pointer);
}

void operator delete[](void* pointer, std::align_val_t /*alignment*/) noexcept {
  std::free(pointer);
}

void operator delete(void* pointer, std::size_t /*size*/,
                     std::align_val_t /*alignment*/) noexcept {
  std::free(pointer);
}

void operator delete[](void* pointer, std::size_t /*size*/,
                       std::align_val_t /*alignment*/) noexcept {
  std::free(pointer);
}

void operator delete(void* pointer, std::align_val_t /*alignment*/,
                     const std::nothrow_t& /*tag*/) noexcept {
  std::free(pointer);
}

void operator delete[](void* pointer, std::align_val_t /*alignment*/,
                       const std::nothrow_t& /*tag*/) noexcept {
  std::free(pointer);
}
