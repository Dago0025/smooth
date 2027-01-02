# Changes

What is under a version here becomes the text of its release, and what the program shows before it updates. So it is written for
those who use Smooth: what they will notice, in plain words.

## 0.6.12

The corrections of the official 0.6.1. Nothing of this version looks or works differently.

### Better

- Alt+Tab lists windows by when you used them. A video that stays on top is no longer always first.
- During a game the numbers for the processor, the memory and the like go on on your other screens.

### Fixed

- Smooth no longer keeps Windows writing to the disk while there are notifications. That could be gigabytes within minutes.
- The taskbar of Windows should no longer flash on a second screen. If it still does for you, tell us how your screens are set up.
- The first letter after Win+Space is no longer lost in Telegram, and programs that listen for Ctrl+Win, such as Wispr Flow, hear it again.
- Ctrl+Esc opens our Start in full-screen games too, and so does Win when a program like PowerToys has swapped it with Alt.
- Icons in the background that were missing after the start of Smooth come back.
- After a menu of the bar closes you can go on typing in the window you were in.
- The frame in Alt+Tab no longer slides behind the pictures of the windows.
- The limits of Claude are right when the Claude app comes as a package of Windows. They could stay at 100%.
- Login codes you copy are kept out of the clipboard history of Windows and are not sent to your other devices. What you copy from Google
  Password Manager in Chrome or Edge is not kept in the clipboard list.
- Settings, to-dos and the clipboard list are no longer lost when another program holds their file while Smooth starts.
- The bar goes back into place after the screen was off. We could not see this one for ourselves, so tell us if it still happens.

## 0.6.11

### New

- A right click on an app in the bar shows what the app itself offers, as the taskbar of Windows does: a new or a private window in browsers, favourite
  and recent folders in Arke, recent projects, documents opened last. Explorer, and a file manager without a list of its own, show the folders
  pinned under *Quick access*. What is rarely needed for such an app, such as another icon or hiding it, is behind *More…*.

### Better

- When the pill says how many tasks are open, a click on it opens them. The clipboard next to it has a button of its own, and Win+V as before.

## 0.6.10

### New

- In the half hour before an event, until it begins, the pill that announces it has a soft glow and an edge in the accent colour. For that time it comes before
  playing music.

### Better

- *Hours*: several things can run at once. Something new no longer ends what ran before; each has its own *Stop*, and each counts its whole time. The
  pill shows how many there are and the time of the first.
- *Hours*: `@` and a few letters call a client by name, anywhere in the line: "@har" and Enter or Tab, arrows for another one. This takes the place of the
  buttons above the field. A list of clients, one on each line, is taken in at the next start if it is put into `%LOCALAPPDATA%\Smooth\clients.txt`.

## 0.6.9

### Better

- *Hours*: what is running shows its seconds, and the button to end it says *Stop*. The square alone looked as if the time stood still.
- A time right after the client is understood too: "Rossi: from 9:30 call", "Rossi: 45m call".

## 0.6.8

### New

- *Hours*, a tab of the home panel to write down what you are working on, for the timesheet. A little clock in the pill opens it. Type "Rossi: call" and
  the time runs, until you stop it or start something else; "Rossi: call 45m" or "Rossi: site 9-10:30" notes what is already done. The clients of
  the last days are one click away. Another day is chosen in the calendar below, and a click on a line puts it back into the field, to change it.
- *Day* and *Week* copy a table for the timesheet: date, day, client, hours, an empty column for ticking off, and what was done. It has one row for each
  client and day, and the hours are rounded to a quarter; that, and a list of clients to begin with, is under *Settings, Home panel*.
- While the time runs the pill shows for how long, never for whom. If nobody is at the computer for more than two hours, the time ends when they left.

### Better

- The island in the middle is as high as the others, also with notifications, music and login codes, which are a little more compact for it. Maximised windows get the
  space.

## 0.6.7

### New

- A bell in the pill, next to the greeting, for messages from WhatsApp, Telegram, Google Chat and Meet. It lights up with their number, and a click opens the
  home panel at *Chats*. While the pill shows music, a timer or an event, it is there only if messages wait. It says how many, never who wrote or what. It
  goes with *Chats apart* in the settings of the home panel.
- Shut the computer down at a time: *Power* in the quick settings has a field for it, as in "23:30" or "45 min", and buttons for half an hour to three hours.
  Five minutes before there is a word about it, and the last minute is counted in the pill, with *Cancel* and *+15 min*. A program with something unsaved can
  still hold it up, as always. Until then the computer does not go to sleep by itself. If you send it to sleep and wake it up later, it is not shut down.

## 0.6.6

### New

- Special characters in the clipboard list (Win+V, or a click on the pill). A row above what you copied has those you used last and the usual ones, such as
  È, «», →, €; a click writes one where you were typing, and what is on the clipboard stays there. *Characters* has all of them in groups. The search finds
  them by name, in English or Italian: "arrow", "caporali", "e acuto".
- The islands of the bar can have softened corners instead of ends like a pill: Settings, *Appearance*, *Shape of the bar*.
- Pages of PDFs and comics have a strip of small pictures at the side, as slides already had. Click one to go there, or scroll through them.

### Changed

- The shadows of the bar, the panels and the menus are much lighter. Settings, *Appearance*, *Shadows* has the old ones, and none.
- The preview of a file is as large as what is in it: a small picture gets a small window, a page one of its shape, a short text a low one. It changes
  from file to file and stays around the same place. If you drag an edge, that side stays as it is until you close the preview; a double click on the edge
  lets it fit again. The size it used to remember for good is no longer used.

## 0.6.5

### New

- With nothing urgent to say, the pill no longer only says hello. It shows the next event of today, or how many tasks are open and overdue, or what sort of
  thing you copied last. What is in a copied text is never shown there, as others may see your screen.
- At rest, a click on the pill opens the clipboard, the same list as Win+V, and files dropped on the pill go there. The clock opens the home panel, which no
  longer has a second, smaller list of the same things. If you liked it better before: Settings, *Home panel*, *Opens what you copied*.

### Changed

- Smooth starts sooner after signing in. Windows makes programs in its list of startup apps wait; Smooth now has a task in the Task Scheduler instead, which
  does not. If you had *Start with Windows* on, this changes by itself the first time this version runs, and Smooth is no longer among the startup apps in
  Task Manager. The switch in the settings works as before.
- If Smooth is there before the Windows taskbar, it hides the taskbar as soon as that appears.

## 0.6.4

### Fixed

- In Arke, the preview stayed at the first file if the line for *Preview program* had been pasted into *Message on selection change* as well. It is understood
  now.

## 0.6.3

### New

- The preview shows e-mails that were saved as a file (EML): sender, recipients, date, the letter as it was designed, and the names of what is attached. Letters
  inside certified mail (PEC) are shown instead of their envelope. Nothing in a letter runs, and pictures from the web are not loaded, so the sender does not
  learn that it was read. The button next to *Open* shows the letter as it was sent, with all its headers.

## 0.6.2

### New

- The preview shows web pages (HTML, MHTML) as a browser does, with their scripts. Links lead nowhere, sound is off, and nothing is kept. A button next to
  *Open* shows the page as it is written, and back.
- Installers (MSI) show what they would put on the computer before anything is installed: version, publisher, services, shortcuts and files.

### Changed

- The left and right arrows lead to the file before or after in every view. In a list with details they did nothing, and in Arke they could fold a folder or
  leave for another one.
- However fast the arrow keys are pressed, or held down, each press counts, in the order of the window the files are in.
- An arrow key pressed while the preview is still opening is not lost any more.
- The name of the next file is there at once, and files that are only passed by are not read. This helps most on slow network drives.
- Previews of other programs that take the keyboard for themselves give it back, and the arrow keys, Space and Escape work in them too.
- Network drives have the name they have in Explorer, such as the one chosen in MasterFTP. If the server does not tell how much room there is, no number is
  made up.

## 0.6.1

Everything of the official 0.6.0, which is below, and:

### New

- The preview shows textures of games (DDS): BC1 to BC7, with and without alpha, in any size, with the format and the number of mipmaps next to the name.
- The preview looks and works like the one built into Arke. It opens at one size and keeps it from file to file; what you drag it to stays,
  and a double click on an edge brings the usual size back. At the bottom are the keys that work, and which file of how many this is.
- A click on a picture shows it in its real size, around the place that was clicked, and another one all of it again. The button in the corner says how
  large it is shown.
- PDF files are shown page by page. The wheel, Page Up and Page Down and the buttons at the bottom turn the pages, and in presentations too; the left and
  right arrows do so where files are listed below each other.
- Ctrl with the wheel, or with + and −, makes text and pages larger; Ctrl+0 brings the usual size back.
- Films and music: K plays and pauses, the left and right arrows go five seconds back and on, F or a double click fills the screen, and there is a slider for
  the volume, which is remembered.
- These keys work while the keyboard is still in the list of files. Up and down always go to another file.
- A button opens the file with a program of your choice (Ctrl+Shift+Enter).
- Comics (CBZ, CBR, CB7, CBT) are read page by page in the preview, like a PDF.
- Apps can be dragged into the folders of Start: those that are pinned, those in the list of all apps, and from one folder into another. Dropped on
  *New folder*, they get one of their own.
- While a folder is being arranged there is a search for the apps to add. Enter adds the first one it finds.
- The card of the disks shows network drives too, as long as they can be reached. They are asked only while the card is open.

## 0.6.0

### New

- Smooth speaks 16 languages: English, Czech, German, Spanish, French, Italian, Hungarian, Polish, Portuguese, Vietnamese, Turkish,
  Russian, Japanese, Korean, and Chinese in both ways of writing. It follows the language of Windows, or the one you choose under
  Settings → General.
- "Dentist tomorrow 3pm" works in all of them, and so does a timer. Smooth also understands the languages of the keyboards you have
  installed.
- A button in the corner shows the desktop, and a second click brings your windows back. Turn on "Show desktop" under Settings → Bar →
  Islands. It can be dragged along the bar like the others.
- Win and Alt+Tab can open Smooth in full-screen games too. They follow what you chose under Settings → Shortcuts.
- Win+N opens the notifications, Win+Ctrl+V the volume of each app, and Ctrl+Esc opens Start.
- The clipboard list has a button that clears everything you did not keep, and buttons to copy, keep and delete on the chosen row.
- The limits of Claude can come from the Claude app, without Claude Code. Choose it under Settings → AI limits.
- A click on the cover or the title of a song opens its player.
- Alt+Tab shows a picture of minimized windows.
- Your own events count down in the pill, not only those from calendar links.
- The list of Wi-Fi networks has a button to look again.
- Every download comes with a checksum and a proof that it was built from the public code.

### Better

- The settings stay open next to other windows, so you can look something up while you change them.
- Login codes from notifications are not written to the disk, unless you keep one. Those that older versions kept there are removed.
- Notifications are read only while something shows them, and only when there are new ones.
- The bars of the player follow the music, also when it is quiet or plays on another output.
- Live wallpapers keep moving while a panel is open.
- Panels leave the disks and the power settings alone until something shows them, so they open faster.
- Search finds names with more accents without typing them, and knows more kinds of web addresses.
- Chinese, Japanese and Korean text is drawn inside the field while you compose it.
- Removing Smooth leaves nothing behind that it added elsewhere.
- The language no longer depends on your region. With Windows in English, Smooth is in English.

### Fixed

- The Start menu of Windows should no longer open together with ours. That happened with games like Counter-Strike 2, on a busy PC, and
  next to PowerToys. If it still does for you, tell us in which game.
- Start opens only when Win was pressed alone, not after a longer shortcut.
- The taskbar of Windows hides also when Smooth starts before it. A restart of Explorer is no longer held up, and icons in the background
  come back after it.
- With space reserved for the bar, windows end where it begins again.
- The bar stays while the menu of an icon in the background is open. Their menus open next to them, and a double click reaches them.
- Notifications of Windows make their sound again.
- Smooth joins WPA3 and older WPA networks, and keeps a saved network when joining fails.
- The brightness of a laptop screen is right on battery, and quick settings notice the charger and waking up.
- Previews of windows come back after the graphics driver was reset.
- A window closed in Alt+Tab no longer leaves a gap, and a last row that is not full stands in the middle.
- "Draw on it" opens the picture in newer versions of the Snipping Tool.
- Space on a button no longer types a space into the search field as well.
- Cleared notifications stay cleared.
- The pill names only programs that really use the microphone.
- The limits of Codex come from the newest session of the account you use.
- Events that repeat once a quarter, every two weeks or on extra dates show on the right days.
- Login codes that look like a year are found, and telephone numbers are not taken for one.
- The calculator reads 5,000 as five thousand, and a price is no longer taken for a time.
- A copy of more than 500 files is kept whole.
- "Run as administrator" keeps what a shortcut hands to its program.
- Steam games are in Start once, not twice.

More than fifty people made this version. For the languages, thank you @AlexBrin, @ltwpzhg3794-cmyk, @NikolaJyun, @giorno3247, @nazunamoe,
@networkchannel, @pavelsiller, @ardakrt, @aquirozdev, @DeadforKen, @miguepaintball, @VitorAf0nso, @luh3o, @recn1, @23xjzjdfqif123175,
@Carpethuret and @Taekominami! For everything else, thank you @4i8, @9050nasser, @AakashMutum, @adityasinha-4real, @akashsaladi,
@benoitzelsmann, @BlackSoul1337, @CJKaufman, @cremedebacuri, @Danielxpj, @daviddimi, @demacrook, @DizaDesire, @dxrk666, @fransobral,
@GOLDSTEALTH, @Hasher95, @Incognito391, @Istiak-ahamed, @lemon079, @lunar-me, @mirpri, @MMETehrani, @Normolo, @p4c1f1cu5, @pyrosensei,
@RevKM, @rudycelekli, @saltlake002, @ssh-gaurav, @uqruu8, @vijaydotin, @vladimirdeynichenko, @VoolFI71, @webtools-dotcom, @X1nDi, @Xiasts,
@yrCodem, @yuvrajsarvaiya505-lgtm, @damian5602, @melkor2193 and @brnmadalena, and everyone who wrote down what went wrong!

## 0.5.3

### New

- The preview goes through a folder: ‹ and › at its top show the file before and the next one. Press Tab, or click into a folder, and the arrow keys do
  the same in the preview itself; Enter looks into what is chosen there, Backspace goes back to the folder.
- Presentations of PowerPoint are shown as slides, with all of them in a strip at the side. PowerPoint is not needed for it.
- CSV and TSV files are shown as a table. A click on the name of a column sorts by it.
- Markdown is shown with its headings, lists, tables and code.
- A file manager of your choice can stand for Explorer: both share one button on the bar, and folders open there. Choose it under *Settings → Bar*, or
  in the menu of its button.

## 0.5.2

### New

- The space bar shows what is in a file, without opening it. Select one on the desktop or in Explorer and press Space; Space again or Esc closes
  the preview, and the arrow keys go on to the next file while it stays open.
- It shows pictures, SVG, PDF, films and music, text and code, folders and archives; Word, Excel and other documents if a program that is installed brings
  a preview for Explorer; and of everything else the icon, the size and the date.
- The wheel enlarges a picture and turns the pages. The buttons at the top open the file or show it in its folder, and so does Enter once the preview has been
  clicked.
- Arke can use the same preview. *Settings → Shortcuts* has the two lines to paste into its settings.
- It can be switched off under *Settings → Shortcuts*.

## 0.5.1

Everything of 0.5.0, and:

### New

- Google Calendar: sign in with one or several accounts under *Settings → Weather and accounts*. Every calendar has its colour and its
  own switch, and what you add in the home panel can go straight to Google.
- Events with a Meet, Zoom or Teams address have a button to join, in the calendar and in the pill shortly before they start.
- Every calendar added by its address has a name, a colour of its own, and says in the settings how many events it has, or why it cannot be read.
- A day shows all its events: the panel grows with them, and what does not fit is one click away. A button opens the day in Google Calendar.
- The to-do list can be the tasks of Google Calendar: late ones, those of today and those without a day in the list, later ones on their day in the calendar.
  Tick them off or add new ones here, and Google has them too.
- Messages from WhatsApp, Telegram, Google Chat and Google Meet have a tab of their own beside the other notifications, from their programs and from their pages in a browser.
- Start and the home panel are larger.
- A click on the battery opens its own panel, with the way to the settings of Windows.
- Folders in Start. Each is a box with its first nine apps in view: click one to start it, or the box to open the folder. A right click on an app
  puts it in one.
- Italian, also for what you type: “dentista domani alle 15”.

### Better

- The home panel, Start, the clipboard list and the quick settings float above the bar instead of growing out of it.
- On low screens the lists in the home panel give way, so that the calendar can be seen whole.

## 0.5.0

### New

- Icons of programs in the background can be pinned to the bar. Choose "Pin icons" in quick settings, or go to Settings → Bar → Tray
  icons.
- With a bar on every screen, each can show only the apps that have a window there. It is "Open apps" under Settings → Bar.
- Panels can float beside the bar, so nothing on it moves when they open. Turn on "Floating panels" under Settings → Bar.
- The preview of a player has buttons for previous, pause and next, and they reach that player and no other.
- The volume of each app is one click away: the arrow next to the volume in quick settings.
- The size of the app icons on the bar can be chosen, from 16 to 32 pixels.
- A middle click can close an app instead of opening a new window. There is a switch for it under Settings → Bar.
- The disk island can show how busy the disk is instead of the free space.
- The accent can be the one of Windows. That also follows programs with moving wallpapers when they set it.
- The brightness of a screen that shows HDR can be changed.

### Better

- Search finds files on all disks when Windows is set to index them.
- New programs show up in Start within seconds, and uninstalled ones leave it.
- A click on a notification opens what it is about when the program says where that is.
- The bar steps aside for more games, not only those from Steam.
- Another tab or another page of the settings changes only what is new, and the rest no longer blinks. Changing a colour or a size no
  longer takes you back to the top of the page.
- Icons in the notification area are sharp.
- A picture of the wallpaper stands in for the glass on Windows 10, and the icons there are no longer empty boxes. Smooth is still made
  for Windows 11.

### Fixed

- SourceTree and other programs that show their progress on the taskbar no longer crash at their start.
- Menus of icons in the background stay open, and the bar no longer covers their last entries.
- Pinned profiles of Chrome and Brave have their own icon, open, and keep their windows to themselves.
- The bar comes back over maximized windows that draw their own title bar.
- Programs that dim the screen or draw on it no longer make the bar go away.
- Alt+Tab goes to the previous window even when the pointer lies over another one.
- Turning off the bar on other screens no longer crashes Smooth when the settings are open on one of them.
- A laptop beside a bigger screen has its brightness back, and a screen that cannot be dimmed no longer dims another one.
- Events made in other time zones show at the right time. Events on weekdays stay away from the weekend, and those that give their length
  have one.
- "timer 1.5h" runs for an hour and a half, not for fifteen hours.
- A screenshot flies into the pill once, not twice.
- The preview of a colour stays in sight while you pick it.

Most of this was made by people who joined in since the last version. Thank you @yanexx01, @W4L0KI, @marotherwise, @ardakrt, @till-tus,
@AetherLapse, @usopp-sama, @VitorAf0nso, @desmonub, @juminai, @MihCWats, @samu-el, @Kukzze, @yrCodem, @uqruu8, @arex6240,
@Jnyananjan, @dlndaii, @n3vzery, @electr0x0 and everyone who wrote down what went wrong!

## 0.4.1

### Fixed

- Maximized windows end where the bar begins. The space for the bar was not kept before, so it covered their edge.
- Pinned programs like Steam and Proton VPN have their icon back, and open with a click.
- Icons of programs in the background stay in the list. Some of them, Proton VPN for one, were gone after a moment.
- Windows of programs that run as administrator come back when you click them on the bar.
- Pins keep the order they have on the Windows taskbar, also when some of the programs are open already.
- Smooth no longer closes right after its start on some versions of Windows when there are a few notifications.
- The bar no longer waits for the Windows taskbar to answer. That could make it hang, most of all on older versions of Windows 11.
- Events that repeat every month show all their dates, and "the second Tuesday" or "the last working day" are understood.

### Better

- Win+B goes to the icons of programs in the background. The arrow keys move between them, and Shift+F10 or the menu key opens their
  menu.

Most of this comes from people who found the cause or sent the fix. Thank you @sakazux, @sh-ayu, @pyrosensei, @pabloescobar-reborn,
@sivasaiboggu and @MortezaFp!

## 0.4.0

### New

- Win+V opens what you copied: texts, links, colours, files, and pictures large enough to see. Type to search, and Enter puts it
  right where you were typing. What you need often can be kept for good.
- A screenshot flies into the pill and waits there for a few seconds. Drag it into a chat or a folder, or point at it for a closer
  look and draw on it. It goes away by itself and stays in the list. If you would rather not see it, there is a switch under
  *Settings → Notifications*.
- Everything in the list can be dragged out into any program.

### Better

- The bar no longer comes out over a game or a video in full screen when the pointer gets to the edge of the screen.

## 0.3.1

### Better

- A program started from Start, from search or from the bar has the keyboard at once. Before, you often had to click into it first,
  most of all with browsers.

## 0.3.0

### New

- The menu of an app in Start and in search opens the location of its file, and uninstalls it after a question. Apps from the Store
  also have a way to their settings there.
- The menu of an app on the bar opens the location of its file too.

### Better

- Menus over a panel are frosted, so that the text under them no longer shines through.

## 0.2.0

The first version to download, and the first that can replace itself with the next one.

### New

- Smooth looks for new versions. The pill says when there is one, a click shows what is new, and one more click brings it. If the
  new version does not start, the old one takes its place again.
- Windows can be moved by dragging their preview out of the bar, also to another screen.
- The agents of T3 Code can speak up in the pill when they need an answer. It is off until you switch it on under Notifications.
- Apps found by searching can be pinned to Start.

### Better

- Alt+Tab lays windows out wider than tall, so two or three of them are next to each other.
- A bar that hides comes back faster, and spreads out from where the pointer is.
- AI limits take less room: small rings on the bar, everything else after a click.
