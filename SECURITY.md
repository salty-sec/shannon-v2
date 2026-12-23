# Reporting a security problem

Shannon starts agents that run commands on your computers, connects to other computers with your SSH keys, and can let a
phone do all of that from outside. A hole in any of these is serious, and we want to know.

**Please report it privately.** On this repository's page on GitHub, open the **Security** tab and choose **Report a
vulnerability**. Only the maintainers can see what you write there. Please don't open a public issue before there is a
fix.

Tell us what you did, what happened, your system and its desktop, and which version you have (`git rev-parse --short
HEAD`). If an AI tool helped you to find it or to write the report, say so, and please check that the problem is real
first.

Shannon is looked after in its maintainers' spare time. You will get an answer as soon as somebody has read it, and
credit for the find if you'd like it.

## What counts

- **The phone link**: getting in without a pairing code or a phone's secret, guessing one, keeping access after
  **Remove**, or reaching it from an address that isn't private.
- **The swarm's message board**: speaking as another agent, reading it without being on the team, or reaching it from
  the network.
- **What a model writes** doing more than being shown: text, a file name, a web page in the preview or a file on the board
  that runs something in Shannon's own window, or gets at its commands.
- **A question that misleads**: Shannon showing one change or command, and something else happening when you press
  **Allow**.
- **The Tools page**: an entry in the registry that runs something other than the command you were shown, or gets at a key
  you gave to another server.
- **A path, a name or an address** that ends up as a command on this computer or on another one.
- A password, key or secret that ends up in a log, a file or a message where it doesn't belong.

## What doesn't

- **Anything done in full access**, or by a step that you allowed.
- **Agents in a swarm editing files and running commands without asking.** They are meant to, and
  [the guide](docs/swarm.md) says so. Getting out of the sandbox that holds them does count.
- **Someone reading along on your own network.** The phone link doesn't encrypt anything itself, and [its page](docs/phone.md)
  explains that and what to do about it.
- **A model that follows bad advice** it read somewhere, as long as the sandbox and the questions held.

The sandbox and the rules for asking are part of Betty. If the problem is there, please [report it to
Betty](https://github.com/salty-sec/betty/blob/main/SECURITY.md). If you can't tell, report it here.

Shannon has no numbered releases yet. Fixes go to `main`, so please check that the problem is still there.
