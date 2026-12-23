# Contributing to Shannon

Thank you for wanting to help. You don't need to be an expert, and you don't need to write code. This page says what
helps most, how to send a change, and the few rules there are.

## Ways to help

- **Say how it runs on your desktop.** This is the most useful thing that takes the least time. Shannon is tried on KDE
  Plasma only. If you use GNOME, Sway, Hyprland, Cinnamon or anything else, [open an
  issue](https://github.com/salty-sec/shannon-v2/issues) and tell us what looks right and what doesn't. A picture says a
  lot.
- **Report a bug.** Say what you did, what you expected and what happened. The form asks for the rest.
- **Say where you got lost.** If a step in the guides or a button in the app confused you, it will confuse the next person.
  A single better sentence is a welcome pull request.
- **Write code.** Small fixes can go straight to a pull request. For anything larger, please open an issue first, so that
  nobody spends a weekend on something that doesn't fit.

Not sure whether something belongs here or with [Betty](https://github.com/salty-sec/betty)? What you see and click is
Shannon. What an agent can do, what it is told, the sandbox, and the connection to a model are Betty. If you can't tell,
write it here, and we'll sort it out.

If you found a security problem, don't open an issue. [SECURITY.md](SECURITY.md) says how to report it privately.

## Using AI tools

**You are welcome to use AI tools, and you have to say so.** Shannon is a program for working with AI models, and much of
it was written with their help, so it would be odd to forbid them. What we ask is that everybody can see where a change
came from.

**Say it in the pull request.** The form has a place for it. Two things are enough:

1. **which tool or model** you used, such as "Claude Code" or "Qwen 4 through Shannon";
2. **what it did**: wrote the code, drew the icon, wrote the tests, drafted the documentation, found the bug, wrote the
   description.

For example: *"The fix is mine. Qwen 4, through Shannon, wrote the two tests, and I changed the second one."*

This goes for code, tests, pictures, documentation, and the text of issues and reviews. A spelling checker, or an editor
that completes the word you were typing, doesn't need mentioning. If you aren't sure, mention it. It is never held against
a change.

**You answer for what you send.** Whoever wrote the first draft, it is your contribution. So please:

- read all of it, and be able to explain why it is the way it is;
- run it, look at it, and run the checks below. "The model says that it works" isn't a test;
- answer questions in a review yourself, rather than passing them to a model and its answer back to us;
- keep it to what the change is about. Models like to tidy up things that nobody asked about.

A pull request that hides its use of AI, or that its author clearly hasn't read, will be closed.

## Sending a change

1. Fork the repository and make a branch from `main`.
2. Make the change. To work on the interface alone, `npm run dev` shows it in your browser with made-up conversations, so
   you need neither Betty nor a model. [BUILDING.md](BUILDING.md) explains the rest.
3. Run the same checks that GitHub will run:

   ```sh
   npm run build
   cd src-tauri
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```

   If you changed how the app behaves, run [its tests of itself](BUILDING.md#the-self-test) too: `tests/run.sh` opens the
   real app and uses it, with stand-ins for the models.
4. If you changed what people see, add a picture to the pull request, in light and in dark. If you changed how something
   works, change its page in `docs/` too.
5. Open a pull request to `main` and fill in the form. A maintainer reads every one before it is merged. One change per
   pull request makes that much quicker.

## What we look for

- **Clear to somebody who has never seen it.** A button says what it does. A message says what happened and what to do
  next, in ordinary words.
- **Calm and quick.** Things move to show that something is happening, never for their own sake, and all of it stops when
  **Motion** is switched off.
- **Good in all five palettes, in light and in dark.** Use the colours that `src/palettes.css` defines, rather than new
  ones.
- **Any model, any engine, any number of computers.** Nothing may depend on one vendor, or on how one person's computers
  are set up.
- **The interface decides nothing about agents.** What may run, and what has to ask, is up to Betty.
- **Written for people.** Documentation uses full sentences that say what a step does and why.

[AGENTS.md](AGENTS.md) says where things are in the code and has the rules in more detail, for people and for the coding
agents they use.

## Two things to be careful with

**Personal details.** Issues, pictures and pull requests are public. Before you send a picture of Shannon, look at the
sidebar and the list of computers: your conversations, folders, and names are in it. The made-up conversations from
`npm run dev` are safe to show. In examples, use invented names, such as `you@workstation` and `192.168.1.50`.

**Other people's work.** Send only what you made yourself, or what has a licence that allows it; say where it came from
and keep its notice. This holds for code and pictures that a tool made for you as well. Please don't send anything taken
from proprietary apps.

## The licence of what you send

Shannon is under the [Apache License 2.0](LICENSE). By sending a contribution you agree that it is published under that
licence, and you confirm that you have the right to do so. You keep the copyright to your own work.

## Being decent to each other

Be patient and kind, assume that the other person means well, and argue about the work, never about who did it. Insults,
harassment and discrimination aren't tolerated, and maintainers may remove comments or people for them.
