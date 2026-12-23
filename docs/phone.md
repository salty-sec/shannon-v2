# Shannon on your phone

The phone app shows what the agents on your computers are doing, lets you answer and steer them, and puts the files
they make on your phone. It runs no agents and no models itself: everything happens at home, in Shannon, and the phone
is a window onto it.

It is an Android app and needs Android 11 or newer. It was made for the screen of a Pixel 9a. Other phones should do, but
nobody has checked how it looks on them.

<img src="images/phone-motion.webp" width="300" alt="A recording: a task is typed, the model works on it, asks before it changes a file, and finishes">

It wears Shannon's own look: the same five palettes in light and dark, the same companions, and the same moving parts.
The recording and the pictures in this file use made-up conversations.

<img src="images/phone-home.webp" width="190" alt="Home, with a box to start work and the conversations below it"> <img src="images/phone-question.webp" width="190" alt="A conversation asking whether it may change a file"> <img src="images/phone-swarm.webp" width="190" alt="The swarm: the agents around their coordinator, and the board"> <img src="images/phone-home-light.webp" width="190" alt="Home in the light theme">

## How it connects

Shannon on your computer has a **phone link**: a small server that the phone talks to. It is off until you turn it on.

```
phone app  ──  home network, or your VPN  ──  Shannon at home  ──  Betty, the swarm, the board
```

- **At home**, the phone reaches your computer over your own network.
- **Away from home**, turn on your VPN (WireGuard, for example) first. The phone is then on your home network as far as
  Shannon can tell.

Please don't forward the link's port on your router. It isn't needed, and Shannon only answers addresses on private
networks, so it wouldn't work either.

## Setting it up

On your computer:

1. Open Shannon, then **Settings**, then **Phone**.
2. Turn on **Let my phone connect**. It lists the addresses your computer has; the one marked VPN works away from home.
3. Press **Show a code**. The code pairs one phone, and works for ten minutes.

If nobody sits at that computer, run `shannon serve` there instead. It does the same without a window, and prints the
addresses and a code. `shannon pair` prints another code later.

If the computer has a firewall, let port 4717 in from your home network and the VPN. With `ufw`, for a VPN on
`10.66.0.0/24`:

```sh
sudo ufw allow from 10.66.0.0/24 to any port 4717 proto tcp
```

On your phone:

1. Install the app (below) and open it.
2. Type the address and the code, and press **Connect**.

## Installing the app

Every pull request and every change to `main` builds the app on GitHub:

1. On GitHub, sign in, open the **Actions** tab and then the newest **CI** run on `main`. (For a pull request: **Checks**,
   then **CI**.) At the bottom of the run's page is a list called **Artifacts**.
2. Download **shannon-phone**. It is a zip with `shannon-phone.apk` in it. If you do this on the phone, the Files app
   opens the zip.
3. Open the APK on the phone. Android asks whether the app you opened it from may install apps; allow that once.
   Play Protect may say that it doesn't know the developer, which is right for an app that isn't from the Play Store.

Or, with the phone on USB and USB debugging turned on: `adb install shannon-phone.apk`.

**Installing a newer build.** Android only installs an update over an app that was signed with the same key, and each
of GitHub's build machines makes a key of its own. Until the repository has a key, uninstall the old app first, then
pair again. To give a repository of your own one, make a key once:

```sh
keytool -genkeypair -v -keystore shannon.jks -alias shannon -keyalg RSA -keysize 4096 -validity 10000
base64 -w0 shannon.jks
```

and put the second command's output in a repository secret called `ANDROID_KEYSTORE`, and the password you chose in
one called `ANDROID_KEYSTORE_PASSWORD` (on GitHub: Settings, Secrets and variables, Actions). Keep `shannon.jks` and
its password somewhere safe: without them, no update installs over the app again.

`BUILDING.md` says how to build the app yourself.

## What it does

- **Home** starts work and lists the conversations, the ones that need you first. Type what you want, and pick the
  computer, folder and model under the box. Open a conversation to read along while the model works, allow or deny a
  step, answer a question, look over a plan, send another message or stop the turn. **Review** shows what changed in
  each file. The gauge at the top opens the details, such as how full the context is.
- **Swarm** shows the agents around their coordinator, with a light running along the wire when a message passes, the
  board as they write on it, and the list of tasks. Tap an agent to read its whole conversation. You can write to one
  of them or to everyone, stop the swarm, and start the last one again. Setting one up is done on the computer.
- **Files** has what the agents sent you, and the files on the swarm's board. **Save** puts one in the phone's
  Downloads.
- **Settings** has the looks, the companion, and two switches. **Tell me when something needs me** keeps the app
  connected while it is closed, and notifies you when an agent asks something, finishes, or sends a file. Android shows
  a small notification for as long as it is on. Swiping the app out of the recent apps ends it until you open the app
  again. **Save files as they arrive** puts files in Downloads without asking.

## How it looks

The phone wears the palette and the companion that Shannon wears on your computer, until you pick others in the phone's
own **Settings**. Before it is paired it wears Aurora. Light and dark follow the phone unless you choose one. **Motion**
turns the movement off, and so does Android's own "Remove animations". The background only moves while a model works, to
spare the battery.

Conversations started on the phone also show up in Shannon's window, and the other way round.

## Files from the agents

While the phone link is on, every agent that Shannon starts gets one more tool, `send_file`. Ask for what you want in
your own words, such as "send me the report when it's done". The file is copied from the agent's work folder as it is,
so pictures, archives and builds work, also from another computer over SSH. An agent can only send files from inside
its work folder, up to 512 MB each. The tool doesn't ask before it sends, because the file only goes to your own
computer and from there to your phone.

An agent that was already running when you turned the link on doesn't have the tool. You can still fetch any file it
wrote or edited: open **Review** in its conversation and press **Save**.

Shannon keeps copies of the last 200 files in `~/.local/state/shannon-v2/outbox`. **Remove** on the phone deletes
Shannon's copy, never the agent's file.

## How it is kept safe

- A paired phone can do what you can do in Shannon, and that includes starting an agent with full access on your
  computer. Treat it like a key to that computer: use a screen lock.
- Each phone has a secret of its own, 244 random bits. Shannon keeps only its SHA-256 (in
  `~/.config/shannon-v2/phone-link.json`), and the phone keeps the secret in the app's private storage, out of
  Android's backups. **Remove** next to a phone in Shannon shuts it out at once.
- A pairing code can be used once, runs out after ten minutes, and ends after five wrong tries.
- Shannon answers private addresses only (`10.x`, `172.16` to `172.31`, `192.168.x`, `100.64` to `100.127`, link-local
  addresses, and IPv6's private ranges), and turns away requests that come from web pages.
- **The link does not encrypt anything itself.** Away from home the VPN does. At home, what the phone and the computer
  say to each other crosses your network as plain HTTP, the phone's secret included, so someone else on that network
  could read it. If that matters to you, keep the VPN on at home too, and let Shannon listen on the VPN's address alone:
  close Shannon, set `"bind"` to that address in `~/.config/shannon-v2/phone-link.json`, and start it again.

## When it doesn't connect

- **"Can't reach …"**: is the VPN on? Is Shannon running, with the phone link on? Does a firewall on the computer
  block port 4717? Opening `http://ADDRESS:4717` in the phone's browser should show a line with Shannon's version.
- **"Your computer no longer knows this phone"**: it was removed in Shannon. Pair it again.
- **Notifications come late or stop**: Android may be saving battery. In Android's settings, under Apps, Shannon,
  App battery usage, allow background usage.
