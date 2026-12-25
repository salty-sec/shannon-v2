# Building Shannon v2

Shannon v2 is a Tauri app: a Rust program (in `src-tauri/`) that opens a window showing a React interface (in `src/`).
On Linux the window is your system's WebKitGTK web view, so nothing as big as a browser is bundled with it. This page
walks through building it from source on Linux.

## What you need

- **Rust**, 1.88 or newer, from [rustup](https://rustup.rs). Check with `cargo --version`.
- **Node.js**, 20 or newer, with npm. Check with `node --version`.
- **Tauri's system libraries**: WebKitGTK 4.1 and the libraries it builds on. On Debian and Ubuntu:

  ```sh
  sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev \
      libayatana-appindicator3-dev librsvg2-dev
  ```

  On Fedora, `webkit2gtk4.1-devel openssl-devel libappindicator-gtk3-devel librsvg2-devel` and the "C Development
  Tools and Libraries" group; on Arch, `webkit2gtk-4.1 base-devel openssl libappindicator-gtk3 librsvg`.
- **[Betty](https://github.com/salty-sec/betty)**, the program that runs Shannon's agents, built from its own repository.
  Shannon finds it on your `PATH`, in `~/.local/bin` and in `~/.cargo/bin`, or where `SHANNON_BETTY` says. It has to be
  new enough to know `betty profiles --json`.
  For a swarm agent on another computer, Betty must be installed there too, with the profile the agent uses in
  `~/.config/betty/profiles/` on that computer.

## Building

From the top of the repository:

```sh
npm install            # the interface's packages, and Tauri's command-line tool
npm run tauri dev      # build and start it, reloading the interface as you change it
```

The first build compiles Tauri and its dependencies, which takes a few minutes; later ones take seconds. To make the
packages you would install:

```sh
npm run tauri build
```

The `.deb` and the AppImage end up under `src-tauri/target/release/bundle/`. On Debian and Ubuntu, install the first with
`sudo apt install ./src-tauri/target/release/bundle/deb/Shannon_0.1.0_amd64.deb`, and Shannon is in your applications menu.
`npm run tauri build -- --bundles deb` makes only that one. The AppImage is one file that runs on most distributions; the
first time, making it downloads a few tools from GitHub.

`shannon serve` runs Shannon without a window, for a computer that only your phone talks to ([docs/phone.md](docs/phone.md)).

## Building the phone app

The phone app is the same Tauri project built for Android: the Rust in `src-tauri/`, the interface in `src/phone/`, and
an Android project in `src-tauri/gen/android/`. GitHub builds it for every pull request (`docs/phone.md` says where to
find the APK), so you only need this to work on it. On top of the list above it takes:

- **A JDK**, 17 or newer.
- **Android's SDK and NDK**, from [Android Studio](https://developer.android.com/studio) (in its SDK Manager: Android
  SDK Platform 36, Build-Tools, Platform-Tools and NDK). Then say where they are:

  ```sh
  export ANDROID_HOME="$HOME/Android/Sdk"
  export NDK_HOME="$ANDROID_HOME/ndk/$(ls -1 "$ANDROID_HOME/ndk" | tail -1)"
  ```

- **Rust for the phone's processor**: `rustup target add aarch64-linux-android` (and `x86_64-linux-android` for an
  emulator).

```sh
npx tauri android build --apk --target aarch64    # an APK to install
npx tauri android dev                             # run it on a phone on USB, reloading as you change it
```

The APK ends up under `src-tauri/gen/android/app/build/outputs/apk/`. It is signed with your computer's debug key unless
`SHANNON_KEYSTORE` names a key of your own (with `SHANNON_KEYSTORE_PASSWORD`).

Most of the phone app can be worked on without any of that. `shannon phone-preview` opens the phone's interface in a
phone-sized window on your computer, with the real connection; only Android's own parts (Downloads, notifications,
staying connected while closed) are stood in for:

```sh
(cd src-tauri && cargo run -- serve)        # in one terminal: Shannon without a window, which prints a pairing code
npm run tauri dev -- -- -- phone-preview    # in another: the phone's interface; the address to type is 127.0.0.1
```

`SHANNON_BETTY=dev/stand-in-betty.py` puts a stand-in in Betty's place that plays a short scripted session, so no
model is needed either.

## Checking your changes

```sh
npm run typecheck                          # the interface
cd src-tauri && cargo clippy --all-targets && cargo fmt --check && cargo test
```

`cargo test` includes the phone link from a phone's side (`tests/link.rs`), with the stand-in Betty, which needs Python
3.11 or newer. With an emulator or a phone on USB, `dev/emulator_tour.py` installs the phone app and walks through its
screens. It finds everything through `dev/screen-reader`, a small accessibility service that Android treats like
TalkBack. CI runs all of this on every pull request.

## The self-test

Shannon can drive its own window: open the screens, hold a real conversation, carry on an earlier one, run a real
swarm, and report what it found on standard output, one `PASS` or `FAIL` a line.

```sh
SHANNON_SELFTEST=1 npm run tauri dev -- --no-watch
```

`SHANNON_SELFTEST=window`, `conversation`, `history` or `swarm` (or several, with commas) runs only those parts.
`history` carries on the conversation that `conversation` leaves behind. All but `window` use the models you have set up,
so they need a running model server, and the swarm part uses the team saved in `swarm.json`. What to ask and where to work
comes from `~/.config/shannon-v2/selftest.json`:

```json
{ "model": "part of a model's name", "folder": "/tmp/shannon-selftest", "pictures": "/tmp/shots", "swarmTask": "..." }
```

The conversation part approves what the model asks for, so give it a folder that holds nothing you need.

Ten parts need no model at all. `tests/run.sh` runs them with stand-ins for the model servers, the speech server and the
microphone, in folders of their own, so nothing of yours is used or changed:

```sh
(cd src-tauri && cargo build)      # a development build, and Betty on your PATH
npm run dev &                      # the interface
tests/run.sh                       # all of them, side by side; or one of them: tests/run.sh recovery
```

`names` renames agents while their swarm runs, `servers` starts and stops model servers (one of them broken), `voice`
talks into every kind of message box, `files` hands a sound from one agent to another and plays it, `messages`
writes to an agent at work, lets a turn run out of steps and fills a context, `recovery` starts a swarm whose models are off, then makes one crash and one hang, and `away` takes away an agent's Betty, its computer (a stand-in
for `ssh` plays that one) and its model. `tools` adds an MCP server from a stand-in registry, here and on that computer.
`git` has one conversation work in a worktree of its own and another in the folder, settles the line that both changed,
and brings the work in. `rewind` closes a conversation, opens it again, goes back to before its first request, and
checks that a line its owner wrote meanwhile is still there. `tasks` has a quick and a slow agent share a list of open
tasks, adds one, takes one away from an agent at work, and leaves one that nobody wants.
`PICTURES=folder` keeps pictures of the screens.

To work on the interface alone, run `npx vite` and open `http://127.0.0.1:1420` in a browser: outside the app it shows
made-up conversations and a made-up swarm (`src/demo.ts`).

The picture at the top of the README is drawn by a script, from the same companions the app shows. After changing one of
them, `python3 dev/banner.py` draws it again.

## Running a swarm without the window

The swarm's back end can run on its own, which is how it is tested across machines without clicking through the
app. Give it a swarm file in the form Shannon keeps (`~/.config/shannon-v2/swarm.json`) and a task for the coordinator:

```sh
cd src-tauri
cargo run --example swarm -- ~/.config/shannon-v2/swarm.json "Build a small inventory tool, split across the team..."
```

It prints the board's messages and tasks, each agent's status changes and steps as they happen, and stops when every
task is done and the coordinator has reported to you (or after `SWARM_MINUTES`, 30 by default).

## When a step fails

- **"Found version mismatched Tauri packages"**: the npm packages `@tauri-apps/api` and `@tauri-apps/plugin-dialog` must
  be on the same minor release as the `tauri` and `tauri-plugin-dialog` crates. `cargo tree -p shannon -i tauri` shows
  the crate's version; pin the npm packages to match in `package.json`.
- **"failed to run 'cargo metadata'"**: npm can't find `cargo`. Add `~/.cargo/bin` to your `PATH`.
- **The window is blank**: in development the interface comes from Vite at `http://127.0.0.1:1420`. Make sure nothing
  else holds that port.
- **"this Betty doesn't list its profiles as JSON"**: the Betty that Shannon found is too old. Build a newer one, or
  point `SHANNON_BETTY` at it.
