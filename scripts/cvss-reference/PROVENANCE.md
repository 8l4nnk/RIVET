# Upstream calculator used only as a test oracle

Source: https://github.com/FIRSTdotorg/cvss-v4-calculator

Revision: c5b0d409ae9f57c44264c6ce5f27d89298e1d32a

LICENSE and four JavaScript files are copied verbatim from that revision.
The production binary uses RustSec cvss 3.0.0 for vector validation and a Rust
translation of the pinned FIRST arithmetic, preserving its rounding behavior.
The production binary does not execute JavaScript.
