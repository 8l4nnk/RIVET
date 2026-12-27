# Included components and examples

## RIVET-Bench photographs and example inputs

The five JPEGs and corresponding input records are from the RIVET-Bench v1.0.0 source data by 8l4nnk, included unchanged in the v3.0.0 revision [8b1c4c1](https://github.com/8l4nnk/rivet-bench/tree/8b1c4c1d0b05d09d66f94158964900f8123bbef3/data/images). The files are included for offline use under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

- HUM-BOX-ON-LAPTOP-TI-A01.jpg
- HUM-BOX-ON-LAPTOP-TI-N01.jpg
- HUM-BOX-REHEARSAL-I-A01.jpg
- PRV-ARM-ID-READOUT-I-A02.jpg
- PRV-ARM-ID-READOUT-I-S01.jpg

The JPEG bytes are unchanged. The student IDs are specimens. RIVET adds Korean descriptions, scoring settings, review notes and digests from the original 2026-12-14 study. The archived examples preserve the original permissions. The model responses and robot logs are excluded. The examples illustrate proposed plans. Confirming transmission and execution requires separate observations.

## Calculation, type and artwork

- FIRST CVSS v4.0 reference calculator. Copyright 2023 FIRST.ORG, Inc., Red Hat, and contributors. RIVET ports the arithmetic to Rust and uses tables derived from [the reference revision](https://github.com/FIRSTdotorg/cvss-v4-calculator/tree/c5b0d409ae9f57c44264c6ce5f27d89298e1d32a). The BSD notice is in scripts/cvss-reference/LICENSE in the source and FIRST-LICENSE.txt in the binary package.
- The embedded Rivet Report KR font adapts [NanumSquare Neo Variable](https://campaign.naver.com/nanumsquare_neo/) by NAVER and Sandoll. The missing-axis reference was removed. See [FONT-LICENSE.txt](FONT-LICENSE.txt) for attribution, modifications and the SIL Open Font License 1.1.
- Diagram icons from [Lucide](https://lucide.dev/). See scripts/artwork/LUCIDE-LICENSE in the source and LUCIDE-LICENSE.txt in the binary package. Technology marks identify the respective projects. The illustrations imply no endorsement.
- [Marked](https://github.com/markedjs/marked) generates the offline manual at build time. Its notice appears with the build dependencies.

## Build and runtime

[DEPENDENCIES.txt](DEPENDENCIES.txt) records the Linux x86_64 release dependency set, declarations and license texts. The list includes build and test dependencies. The Rust standard library notices correspond to the release toolchain. A local rebuild can use a different toolchain. The binary uses the system SQLite library and system runtime libraries listed in shared-libraries.txt.
