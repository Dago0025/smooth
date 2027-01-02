# How Smooth works

This is the map: what the parts are, which rules hold them together, and the reasons that cannot be read from the code.

## Rules

1. **The taskbar can always be brought back.** Everything that touches it is written so that the program may die on the next line.
2. **Nothing runs when nothing happens.** The program sleeps in `GetMessageW`. There are no frames, no polling for things that can
   announce themselves, and what must be polled (processor load, for example) is polled only while it is on screen.
3. **What moves is moved by the compositor.** The program says where things should end up; Windows' own compositor gets them
   there, on its own thread and at the refresh rate of each screen. A busy program does not make a movement stutter.
4. **What can be decided without Windows is decided in `core`** and has tests.
5. **No guest code in other programs.** No injection, no hooks inside other processes, no changed system files.

## Crates

```
motion   springs; no dependencies            ┐
shapes   colours, palettes, rectangles       ├ MIT or Apache-2.0, usable on their own
compose  glass, text, small moving parts     ┘
core     settings, dates, search, parsers, which button belongs to which window
platform windows, keys, sound, media, network, notifications, taskbar, tray
shell    state, views, input, and the loop that ties them together
```

`compose` knows nothing about the shell, `platform` draws nothing, and `core` has no Windows in it.

## One screen

Each monitor has a pair of windows covering all of it:

- the **showing** window has no redirection bitmap, holds the tree of visuals and lets every click through;
- the **input** window is invisible and has a region cut to the islands and panels, so clicks elsewhere reach whatever is below.

One pair per screen, however many islands there are, is what makes a pill able to grow into a panel without any window being
resized. With *Floating panels* enabled, the same pair draws the panel separately and leaves the islands in place.
Neither window ever takes part in Alt+Tab, Win+Tab or “show desktop”.

Above the painted content come live window pictures from the window manager (`compose/thumbs.rs`).

## Glass

A `Glass` is a backdrop, a tint, a rim, a shadow and content. All of them are tied by expressions to **five numbers in one property
set**: x, y, width, height, corner radius. The springs run on those numbers. The parts cannot drift apart while the shape
changes, because none of them has a size of its own.

The islands have ends like a pill, or corners of 12 (`look.corners`); `views::radius` decides, and what is lit inside an island is never rounder than it.
The shadow is one small picture stretched as a nine-grid, so its corner has to be about that of what stands on it: the islands have a style of their own,
the panels another. How dark it is comes from `look.shadow`.

Three backdrops: *live* (blurred windows behind, from the host backdrop brush), *wallpaper* (a blurred picture painted once, the
cheapest that still looks like glass) and *solid* (also used when Windows is told to show no transparency).

The live backdrop shows what is behind the *window*, never the glass below in the same window. So a menu, which opens over panels, has a second
blur between backdrop and tint that takes care of those (`Glass::over`).

## Movement

`motion` describes springs by angular frequency and damping, and keeps an exact model of each one that runs. When a movement is
interrupted, the model supplies the position and the velocity at that moment and the next spring starts from there. This avoids asking
the compositor, whose answer would be a frame old.

Measured, because the documentation says otherwise: what the Windows spring animation calls `Period` is `1/ω`, not the time of one
oscillation.

Three things move on layers of their own, so that they never have to know about each other:

- An island sits in a *carrier* (`compose/play.rs`) that takes it over the edge of the screen and back. All islands set out from the pointer: the delay grows
  with the distance to it, and what is close starts smaller and is damped less, so it swings further. That is why the bar looks fullest where the
  pointer is. A carrier that is called back halfway turns around where it is.
- An app icon is two visuals. The outer one glides along the bar and grows under the pointer, by an expression; the inner one is squashed by a click
  and hops.
- The highlight of a button is squeezed, and a round light clipped to the button spreads from the click. It is thrown away afterwards.

To put a moving value somewhere *at once*, start an animation of a millisecond (`glass::put`). Stopping the old one and setting the value looks right
and is wrong now and then: the compositor skips a value it believes to be there already, and does not know where an animation has left it.
For the same reason a spring from a value to the same value is not started at all.

If Windows is set to show no animations, values jump and only short fades remain.

## Painting

A view is a function `fn(&mut Ui)`. It draws itself and, in the same pass, records what it is made of: clickable spots with their action and
accessible name, and things that must move (progress, wave, caret, running text). The record is then used for hit
testing, keyboard focus, hover frames and screen readers. There is no tree of widgets that could disagree with the picture.

Everything that changes has a topic (a bit). A message sets bits, and a surface repaints if it cares about one of them. Long lists are
painted in strips, only near what is visible.

Direct2D draws into composition surfaces. The device is WARP, Windows' software rasteriser: the pictures are small and
rarely change, and on the computer this was written on the driver of a hardware device alone took the program from 31 to 110 MB. The blur, the springs and the blending are done by
the compositor on the graphics card either way. The device can be lost at any time, so everything on it can be rebuilt.

Icons are taken straight from the files they are in. The usual way, `IShellItemImageFactory`, leaves every icon it has touched in a list of the shell's, at
256×256 and for as long as the process lives, which made 48 MB for some 230 apps.
A program with no icon in its file is asked for the one its window shows.

## The loop

```
wait → window procedures write events into a queue → events and messages from
threads change the state and set topics → repaint what cares → publish names
for screen readers → wait
```

A window procedure only writes down what happened. Nothing re-enters the program halfway through a change, which is what makes one
mutable `App` possible without locks.

Four things learned the hard way:

- wait in `GetMessageW` with a timer, not in `MsgWaitForMultipleObjects`: the compositor sends out changes from inside `GetMessageW`;
- `GetMessageW` handles *sent* messages without returning, so an event written down there is followed by a posted one;
- the dispatcher queue controller must live as long as its thread;
- do not touch the compositor in a tick that changes nothing, because every touch makes it draw a frame.

Slow work (files, network, icons, sound, media) lives on other threads and answers with messages.

## Keys

The low-level keyboard hook has a thread to itself and only runs a small state machine (`platform/keys.rs`, tested key by key). If the hook did
not return within the time Windows allows, it would be removed without notice, so nothing else may happen there. The machine also compares
its idea of the held keys with the real one, since key releases disappear behind the lock screen and administrator prompts. And a release always
goes where its press went: if Windows saw Ctrl go down and not come up, it would stay down for every program.

Windows opens its own Start when Win is released and no other key came in between, so a key without a meaning is slipped in. While some games
run, even minimised, Windows takes no keys from other programs. That is tried out when Win goes down in a game, and outside of one once Windows
has refused a key, until it takes one again. Not at every press: other programs see that key too, and Telegram lost the next letter over it. If it
fails, Windows never hears that Win is down, and what it would have done with Win+E and the like is done by the shell (`Key::Native`). In a game only
Win on its own and Alt+Tab are taken, everything else stays with Windows.

Not everything that changes the volume is a key. A gesture on the touchpad goes straight to Explorer, which shows its bubble. When that window
appears and the volume changes at the same moment, the window is hidden and the pill speaks instead (`core/bubble.rs`). One without the other is
somebody else's business: a program that sets the volume by itself, or the brightness, which has the same window.

## Handing on the keyboard

Start needs the keyboard, so its window is the one in front when something is launched from it. Windows lets a program we start take over from there,
but takes that right back at the next key, and the release of Enter is one. A browser that is running already never had it. The new window would then
lie on top without the keyboard. So whoever starts something says so (`App::expect`), and the first window that is new, or that flashes because it may
not come forward, is brought to the front by us. If the keyboard has moved on in the meantime, nothing happens. If no window comes, the keyboard
goes back to where it was before Start.

## Looking into files

`shell/look.rs` starts the preview, `shell/viewer.rs` is the preview, and `platform/look.rs` asks Windows about files. What kind a file is, how its text
is read and what other programs may ask for is decided in `core/look.rs`.

The preview is a process of its own, `smooth --look <file>`, and there is one at a time. It loads what other programs bring along for the preview pane of
Explorer, and those may hang or crash. If it does not answer within one and a half seconds it is ended. When it is closed nothing of it is left.

The hook asks where the keyboard is only when Space is pressed: in a list of files of Explorer or the desktop, and not where a name is being changed. A space
right after a letter belongs to a name being typed. Explorer gets the key as well; only the Escape that closes the preview is kept from it.

The preview does not take the keyboard, so the arrow keys go on choosing files in the window it belongs to. It says on its window which other keys it
can use for what it shows (`core::look::wants`), and the hook sends it those instead of giving them to the list. While it is open it looks there ten times a
second for what is selected. A click into the text takes the keyboard, to copy from there; other clicks do not.

It is laid out like Quick Look of Arke, down to the greys and the keys, so that there is one way to look into a file and not two. Only the look and the
behaviour are the same: Arke is under the AGPL, and none of its code is in here. What the preview remembers (the volume) is in `look.json`, as
the settings are the bar's to write.

The window is as large as what is in it asks for (`Viewer::wish`), within a frame that `core::look::card` sets, and keeps its middle from file to file. A film
and the text box say how large they are only once they are there; other programs' previews and web pages never do, so those get a usual size. A side the user has
dragged is kept until the window is closed.

The small pages at the side are drawn on a thread of their own, only those in view, and those that have scrolled away by the time it is their turn are left out.
For a comic it reads the archive a second time, so that the large page never waits for a small one.

Textures of games (`core/dds.rs`) are unpacked here, as Windows reads only three of their formats.
Comics are opened with `archiveint.dll`, the library of Windows behind `tar`, which knows RAR as well (`platform/comics.rs`). It reads
an archive only forwards, so it stays open at the page that was read last.

Other programs ask through the pipe `\\.\pipe\Smooth.Look.<SID of the user>`, one line of UTF-8 per connection:

- `Toggle|<path>` shows this file; if it is the one shown, it closes.
- `Switch|<path>` shows this one instead, if anything is shown.
- `Close` closes.

That is the form the setting *Preview program for Quick Look* of [Arke](https://github.com/Koimsurai/Arke) can send, so nothing has to be changed there. Arke does
not hear when the preview is closed in another way than by its own space bar, and then does not send the next change of the selection. As `Toggle` with another file shows
that file instead of closing, the next Space puts it right.

Left and right show the next file, wherever the keyboard is, unless there are pages to turn or a film to move in; so do the buttons. In a window of
Explorer the selection moves along, in the order it has there; otherwise the files go by their names.

Presentations are read by `core/slides.rs` from the packed XML and painted by `shell/deck.rs`, so they look the same whether PowerPoint is there or not, and a
slide is there at once. It knows what most slides are made of: layouts, masters, colours of the design, text, pictures, simple shapes, tables, SmartArt
by the drawing that comes with it. Charts are drawn anew from their numbers by `core/charts.rs`, so they say the same but look simpler. Three small crates came with this and Markdown: `miniz_oxide`, `roxmltree`, `pulldown-cmark`.

Web pages are shown by WebView2, the browser that is part of Windows 11 (`platform/page.rs`, crate `webview2-com`). Their scripts run, as many pages are empty
without them, but in the sandbox of the browser: no way to another address, no windows, downloads, dialogs or permissions, no sound, and a private profile, so
nothing stays. Without WebView2 the page is shown as text. Installers are read as the database they are (`platform/msi.rs`, `core/msi.rs`) and written out as
Markdown; nothing in them runs.

Letters (EML) are read by `core/mail.rs` with the crate `mail-parser` and shown by the same browser, but with nothing allowed: no scripts, and every address is
answered by the program itself, from the file or not at all. The letter is in a frame of its own, so that it cannot paint over who it is from.

Steps with the arrow keys are counted in one place (`Viewer::step`), one search at a time, so that none is lost and none starts from an old file. In Explorer
the preview selects the next file itself. Arke cannot be told to, so it gets the arrow key that means "next" in its view: right if its files lie side by side,
which it tells screen readers, or else down. A preview of another program may take the keyboard; the hook then sends the arrow keys, Space and Escape to the
preview (`core::look::GUEST`).

Text, web pages and other programs' previews are windows inside the preview; everything else is painted. SVG is drawn by Direct2D, which knows no text and no style sheets in it.

## Another file manager

With `bar.files` an app stands for Explorer. `tasks::button` gives the windows and the pin of Explorer to its button; the pin itself stays what it was, so
that switching back is enough. *End task* on that button leaves Explorer alone, as it is also the desktop. Folders are opened by `shell/files.rs`: the
program gets the folder, and Arke, through its `--api`, also the file to select.

## What apps offer

The menu of an app begins with what the app left with Windows for its own menu on the taskbar: groups of places, and things it can do. For each app there is a
file in `Recent\CustomDestinations`, named after a sum of the name Windows knows the app by. `core/jumps.rs` finds the name, takes the file apart, and decides how
much of it fits; the entries are shortcuts, which `platform/jumps.rs` lets Windows read. The form of the file is not documented by Microsoft, so what is not
understood is left out. A program can name itself only once it runs; if no file has the name of a program, the one that starts this program is
taken. Files Windows writes down itself (*Recent*) come from `IApplicationDocumentLists`, and are not shown if that is switched off in Windows.

Nothing may move in a menu that is open, so the menu waits for the answer, a quarter of a second at most, and keeps what it opened with. An answer
that comes later is there the next time. Nothing is read before somebody clicks.

## What was copied

`core/stash.rs` keeps the list, `shell/clips.rs` does everything with it. Pictures are saved the way they were copied, each in a folder
of its own, so that the file can have a name that says something wherever it is dragged to. The folder is named after the
picture, so the same one is never there twice. There is room for 60 pictures and 150 other things; what is kept for good does not count.

Pasting is a short wait rather than an action. The thing goes on the clipboard, the window from before gets the keyboard back, and Ctrl+V is only
pressed once that window has had it for a moment and *every key is up*. An Enter still held down would repeat in the other window, and in a chat that
sends the message. If the window does not come, or runs as administrator, it stays with copying, and the pill says so.

The signs (`core/signs.rs`) are written with `SendInput` as letters and not pasted, so what is on the clipboard stays there. Only where no keys can be sent they
are copied. Their names are in that file, in two languages at once, as a search should find them by either.

A picture counts as a screenshot if it comes from a program that takes them, or right after the keys for one. It then flies from
the pointer to its place in the pill. While the editor of the Snipping Tool is in front, each stroke copies the picture again;
only the last version is worth keeping, so it replaces the one before.

Windows runs a drag in a loop of its own until the button is let go. That loop has a thread for itself (`shell/take.rs`), which borrows the state of the
mouse from ours, or the bar would stand still for as long. Only copying is offered, so no program can take the file out of the list.
The picture on the pointer is ours: Windows draws one only over programs that ask for it, and none on the way there. It leans back from the way it
goes, and a screenshot that nobody took flies back into the pill.

## Taskbar

1. `hide` writes the current state of the taskbar to `taskbar.txt`, then sets it to hide itself and hides its windows. While the file
   exists there is something to put back. The windows are made see-through as well, because Explorer shows them again now and then, and
   they would flash before they are hidden again. A property on each window says so and what it was like before.
2. The guard process waits for the main one to end, for whatever reason, and puts it back. It is started by an intermediate process that ends at once,
   so it does not belong to the process tree of the main one and “End process tree” does not reach it.
   If Explorer is down at that moment, the guard keeps trying for ten minutes.
3. If both die, the next start (or `smooth --restore`) finds the file.
4. If Explorer restarts, it broadcasts `TaskbarCreated`. The new taskbar is hidden again. It is told to hide itself only if it does not already:
   being told makes Explorer arrange its taskbars anew, and it may show one of them again over that.

Right after signing in there may be no taskbar yet. Then nothing is written down, as nobody could say how it was, and the taskbar is hidden once it appears.
Our own host for the tray icons waits for that too, so that Explorer does not find a stranger with its name while it starts.

Whoever asks Explorer for something waits for its answer. That is what the thread `taskbar` is for: the interface only ever leaves a
request there and goes on, even if Explorer never answers. On the way out it waits two seconds, and leaves the rest to the guard.

The bar reserves its strip as an ordinary app bar, so maximised windows end above it. A bar that hides by itself reserves nothing.
When our tray host forwards an app bar message to Explorer, it re-allocates the shared `APPBARDATA` block for Explorer's process and
copies Explorer's updated rectangle back, so in-process, elevated, and third-party app bars work without spawning helper processes.

## Starting with Windows

Explorer lets the programs under `Run` in the registry wait, until the computer is idle and one after the other. So Smooth has a task of its own that runs when
the user signs in (`core/startup.rs` writes it, `platform/startup.rs` hands it over). That needs no administrator. If it is not allowed, the entry under
`Run` is used after all, and an entry from an earlier version is exchanged for the task (`install::hurry`).

While a task runs, *End* takes along all it has started: the bar, the guard, and every program opened from Start. So the task runs `smooth --start`,
which starts the bar and ends. The task is over then, and there is nothing left to end. The priority is set, because tasks get a low one, which everything started from Start would inherit.

That early, services of Windows may not answer yet. The threads for sound, media and notifications ask again for a minute (`util::patiently`).

## Switching off at a time

The rules are in `core/shutdown.rs`; the shell only does what a `Step` says. A plan is a time on the clock, not a span, so it survives a change of the clock
and a sleep. It never goes off without its countdown having been shown, nor on a computer that was asleep at that moment. Smooth does it itself rather than
with `shutdown /t`, which ends programs together with what is unsaved in them. The plan is kept in `shutdown.json` for the next copy after an update, and
thrown away when Windows ends. While there is one, `SetThreadExecutionState` keeps the computer from falling asleep.

## Hours

`core/hours.rs` is the log for the timesheet: it understands a line, keeps what runs, and makes the table. Things run side by side and each ends on its own; none takes time from another. `shell/hours.rs` does what is
clicked, `views/hours.rs` is the tab. A line is `client: what`, with a length or two times at its beginning or end; a client who is known needs no colon, and `@` calls one from
anywhere (`meant` ranks the names, `named` puts the chosen one in front).
What cannot be told apart from ordinary words stays a word ("phase 2-3", "ticket 25"), and work without a client is kept as *to be assigned*
rather than refused. Changing a line means writing it again: `Work::line` gives the text that `parse` turns back into the same thing.

Nothing ticks for it. The minute that moves the clock also says that somebody is there (`Log::seen`), unless the computer has not been touched for five
minutes. If the last such moment is more than two hours ago, because of a night, a sleep or a shutdown, the work ended then. The bar is seen by everybody in a shared
screen, so the pill shows only the time; the client is in the bubble.

The columns are those of the sheet of COMPILATORE ORE, and rounding is done for each client and day, not for each line.

## The light around the pill

`State::soon` says that the pill shows an event that begins within half an hour. `Glass::light` then fades in two visuals made only once they are needed: a nine-grid
picture in the accent colour under the glass, and a line along its edge. They follow the shape by the same expressions as the shadow, and stand still, so
nothing is drawn while they are there. A new accent colour or shape throws them away, and `restyle` lights them again.

## Hiding

What a screen shows of the bar is one of four things (`Side` in `shell/overlay.rs`): all of it, only the pill, only a panel in the middle
of the screen, or nothing. A pure function decides, from whether the bar is unwanted there (a full-screen window, the setting, a window that
reaches it), whether the pointer called it back, whether something of it is open, and whether the pill has something to say.

- The islands are one row in the middle of the screen. A pill that comes out alone takes the middle itself, and slides to its place in the row
  if the rest of the bar follows.
- With nothing to show, the window is hidden too, so the system can hand the screen to a video or a game directly.
- The input window keeps a thread of two pixels along the edge. Touching it lights up the place at once, and 30 ms later the bar comes out
  from there. It leaves once the pointer is 80 units away.
- What is full screen has the edge to itself, without the thread. A video has buttons down there, and in many games the pointer wanders about
  unseen while the mouse turns the view.
- The space between an island and the edge belongs to the island. The pointer that called the bar is right there, so it already points at something,
  and the edge is easy to hit.
- To notice windows that come close, Smooth listens to the end of every move, and to changes of place only from the thread of the window in
  front: listened to globally, they are reported for everything that moves, the pointer included. A look every two seconds catches the rest.

## Moving windows

A preview dragged out of the bar becomes a card of its own (`Overlay::haul`). It follows the pointer without a spring, on every
screen it touches, so between two screens each shows its part. The outline is where the window will go; no outline means that
letting go changes nothing: over the bar, over the place the preview came from, or on the same screen for a maximised window.

`wins::landing` works that out from the window as it is now, and `wins::move_to` does it. An ordinary window keeps its size,
corrected for the scale of the other screen, and its invisible edges do not count. A maximised one has to be restored first:
Windows keeps it on its screen otherwise. Everything is posted, never sent, so a program that hangs cannot take the bar with it.

The live picture is moved, not registered again, or it would blink with every step of the mouse.

## Notification-area icons

Programs send their icons to the window of class `Shell_TrayWnd`. Smooth has one of the same name in front of Explorer's, reads each request, and
passes it on unchanged, so Explorer stays up to date and takes over without a gap when Smooth ends. The layout of those requests is
not documented by Microsoft; the notes of the [ManagedShell](https://github.com/cairoshell/ManagedShell) project (Apache-2.0) were the source.
The parser accepts any bytes without panicking.

## Limits and faces

Plan limits are read, never asked for. `core/usage.rs` turns each source into the same accounts: the files T3 Code refreshes in
`~/.t3/caches` (only the limits; the rest of those files is left alone), the sessions Codex writes down, what Claude Code hands to its status
line, the history the Claude app keeps of its percentages (without when they start over; that is taken from another reading if one knows), and files or addresses in a format of our own. The same account from two sources is one account, with the newer numbers. An
account T3 Code has not refreshed for a day longer than the others is a leftover and is not shown. Numbers, bars and rings say what is left, unless the settings ask for what is used.

The agents of T3 Code come from its database, `userdata/statev2.sqlite`. It is opened read-only and only for the length of one query (3 ms on a
database of 1.2 GB), because T3 Code replaces the file when it tidies up, and only after its write-ahead log has changed. The query asks for
titles and states, never for messages. `core/agents.rs` decides what they mean, by the rules T3 Code applies itself. A database this does not
understand is the same as none.

Windows gives other programs the words of a notification but not its picture. That is in the original text, which Windows keeps in
`wpndatabase.db`. Everything is read from there: it is opened read-only, with the SQLite that comes with Windows, and only when its size or time, or that
of its write-ahead log, has changed (`core/looks.rs`). Windows tells when something is written to that folder, so in between there is only one look a minute, for
those that run out. Asking Windows for the list has it write all of it anew, 280 MB each time with 30 notifications,
which a program that looks for changes takes for one. So that is only done when reading stops working, once a minute at most, and not again until something other than the
question itself has changed the file. Then the icon of the app is shown instead of the picture.

The same text can say where a click leads. An address that anybody can open is opened; what only the sender understands is not guessed at, and the app
comes forward instead. A message never puts a window away, as a click on the icon does.

## Panels

With *Floating panels*, on from the start here, panels open at a gap (`layout::FLOAT`) above the bar, which stays as it is; without it they grow out of their
island. `layout::room` says how high they can be, so that even the tallest does not touch the bar.

## Google Calendar

`core/google.rs` knows what is asked and what the answers mean, `shell/google.rs` does the asking. Signing in is the way RFC 8252 describes for programs on a
computer: the browser, a code sent to a port of this computer that is open only meanwhile, a `state` nobody can guess, and PKCE. Everybody brings
a client of their own, because a secret in an open program is none and a shared quota would be everybody's problem.

The permission lasts, so it is encrypted (`util::seal`); the tokens made from it live an hour and are never written down. If Google says `invalid_grant`, the
account is shown as signed out and its last copy stays. If an event cannot be added, it becomes an ordinary one of this computer: nothing that was typed is lost.

## Uninstalling

Windows has a list of apps and a list of uninstallers, and nothing that ties one to the other. `core/removal.rs` does, by the name without its
version, the program the entry shows as its icon, and the folder. A folder that holds several entries proves nothing, and two entries that fit equally
well are none. Then, and for everything without an entry, the menu leads to *Installed apps* in the settings of Windows.

Packages are removed by Windows directly, games by Steam, and the rest by their own uninstaller. Quite a few of those ask nothing, so Smooth does, and
names what the entry says: “Git”, not the “Git Bash” that was clicked. As uninstallers copy themselves elsewhere and end at once, the end of the
process means nothing. An app counts as gone when its entry is, and only then do its pins go.

## Updating

`shell/update.rs` does it, `core/release.rs` reads what GitHub says. Smooth looks for a new version 40 seconds after it starts and every six hours, and tells about each
version once. It never installs anything by itself.

A release counts if it is neither a draft nor a preview, its number is higher, and it has a file `smooth.exe` in this repository with a
SHA-256 sum. The sum is the one GitHub works out for every uploaded file, and nothing is run before it matches. It guards against a broken download, not
against somebody who can publish releases here; that would take a signature.

A running program cannot be overwritten, but it can be renamed. So:

1. The download goes next to the program as `smooth.new.exe`, and has to answer `--version` with `Smooth x.y.z`, the version it was announced as.
   A file for another processor, or one that a virus scanner took away, fails here, while nothing has changed yet.
2. The program is renamed to `smooth.old.exe`, the new one to `smooth.exe`.
3. `smooth.old.exe --handover` waits for the running copy to end, starts the new one and watches it for 20 seconds. If it ends badly or has no
   windows by then, the names are changed back, the old version starts, and says what happened.
4. The new copy deletes `smooth.old.exe` once that is over.

So two things have to stay as they are, because older versions rely on them: the name of the file in a release, and the answer to `--version`.

GitHub answers “not found” for a repository that is not public. In that case Smooth asks `gh`, GitHub's own command line tool, if it is installed;
it signs in by itself, and Smooth never sees a token.

## Files

In `%LOCALAPPDATA%\Smooth` (or the folder in `SMOOTH_HOME`):

| | |
|---|---|
| `clients.txt` | a list of clients to take into the settings at the next start; then it is gone |
| `config.toml` | settings; a wrong value falls back alone, an unreadable file is kept as `config.broken.toml` |
| `todos.json`, `events.json`, `hours.json`, `stash.json`, `screen.json` | your data |
| `stash` | the pictures that were copied |
| `taskbar.txt` | there only while the taskbar is hidden |
| `google.bin` | the key and the permissions for Google Calendar, encrypted for this user by Windows |
| `google-tasks.bin`, `google-tasks.json` | the address of the script with the tasks, encrypted in the same way, and their last copy |
| `calendars` | the last copy of every calendar, for times without a network |
| `timer.json` | there only during an update: the timer that was running |
| `update.json` | which version ran last, and which one you have been told about |
| `claude.json` | the last plan limits Claude Code reported |
| `crash.txt` | the last panic, if there was one; it is not sent anywhere |

Every file is written next to the old one and then swapped in, so a power cut leaves either the old or the new version.

## Trying things

- `smooth --try` starts beside the taskbar and takes no keys.
- `smooth --render <view> out.png [light] [pl|ru] [scale=1.5] [wall=picture.jpg]` paints one view with made-up data and no window: `bar`, `home`,
  `month`, `notes`, `start`, `search`, `clips`, `clips-pictures`, `shot`, `quick`, `wifi`, `sound`, `weather`, `switcher`, `settings-look`, `widget-ai`, `pill-timer`, `update`, `updating`…
- `smooth --render layers <folder> <view>…` takes views apart: the content without the glass, icons on their own, and `layers.json` with where it all goes.
  Views can have a value there, such as `pill-volume:0.4` or `search:timer 10`. Pictures and the film are put together from these.
- `SMOOTH_HOME` is the data folder. Two copies with different folders can run at once.
- `SMOOTH_SCREEN=1` uses that monitor only, counted from 0; `1,2` uses both. `SMOOTH_TEST=1` is for automatic checks: the program takes neither the focus nor the clipboard.
- `cargo run -p smooth-platform --example probe -- <part>` prints what the platform layer sees.

## Left out on purpose

- An assistant to chat with: not before 1.0. It needs keys, a renderer for answers, and a good reason to be in a shell.
- Updates that install themselves: a shell should not restart in the middle of something.
- Replacing Win+Tab and virtual desktops: Windows has no public interface for them.
