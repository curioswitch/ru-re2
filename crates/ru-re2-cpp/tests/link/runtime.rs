// Copyright (c) CurioSwitch (oss@curioswitch.org)
// SPDX-License-Identifier: MIT

//! A stand-in for Envoy's rust_runtime. It is empty, so rustc builds a static
//! library holding std and the allocator shim for the rlibs in the binary.
