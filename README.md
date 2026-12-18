# openp41ge

A browser for the Mac whose tabs hold cards: web pages, PDFs and other documents, and threads with
your own AI (Claude or ChatGPT), arranged side by side. In beta. Website and downloads:
[openp41ge.dev](https://openp41ge.dev).

The app is in [`apps/openp41ge`](apps/openp41ge): [Tauri](https://tauri.app), with macOS's WebKit.

```sh
cd apps/openp41ge
cargo build && ./target/debug/openp41ge   # a development build, its data kept apart
cargo test                                # the app's tests
node --test test/reader.test.mjs          # the PDF reader's (nothing to install)
```

Turning Word, Excel and PowerPoint files into PDFs is a crate of its own, `convert`, checked against
Office's own PDFs of the same documents:

```sh
cd apps/openp41ge/convert
cargo test
cargo build --release --example convert && node tools/check.mjs
```

Plans are in [`plans`](plans). Releases are made by the Release workflow, the website
(`apps/openp41ge/site`) published by the Website workflow.

SmartDoc, SmartSpec, SmartPlan, SmartPrep, SmartAd, SmartStudio and SmartDesktop, the Electron apps
that were here until December 2026, are in
[tw050x/smartdesktop](https://github.com/tw050x/smartdesktop).

## Licence

MIT, see [LICENSE](LICENSE). The PDF reader and the bundled fonts hold others' work, under the
licences beside them (`apps/openp41ge/ui/reader`).
