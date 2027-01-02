---
id: 3d-scene-settings
title: 3D scenes
group: reference
place: settings/3d-scenes
tour: 3d-scene-settings
---

# 3D scenes

3D scenes are drawn by [Blender](https://www.blender.org/), a free program you install yourself. [Settings › 3D scenes](bardo:go/settings/3d-scenes) finds it, tests it and picks the card that draws. Testing and drawing are free: everything runs here, and nothing is sent anywhere. Only having a scene [written](scenes.md#3d-written) uses an AI provider, and is paid. [Show me around](bardo:tour/3d-scene-settings).

<a id="blender"></a>
## Your Blender

Bardo draws with Blender **4.5 LTS**, and with **5.2 LTS or newer**. It never installs, updates or changes Blender.

1. Download the Windows installer (`.msi`) from [blender.org](https://www.blender.org/download/) and run it with its own choices.
2. Come back to this page. **Draw with** shows **Automatic**: the newest Blender in the place its installer uses.

**Use another…** picks the program of a Blender installed elsewhere. One unpacked by hand from a `.zip`, or that came from the Microsoft Store, is usually refused with **Install Blender with its installer**: the isolation cannot read its folder, and Bardo changes no permission of a folder it did not make.

<a id="isolation"></a>
## How it runs

What builds a 3D scene is a small program, so Bardo does not trust it, not even when Bardo wrote it, and least of all when [a text model did](scenes.md#3d-written). Each time, Blender runs out of sight and isolated by Windows: with no network, unable to open your files, your saved passwords, your clipboard or your screen, and unable to start another program. It writes only in a folder made for that run, which is removed after it. A run that takes too long, or fills the memory or the disk, is ended.

It can still read what every program on Windows can: the names of installed programs, and your part of the Windows registry, with recent files and what other programs wrote there.

<a id="test"></a>
## The test

Nothing is drawn with a Blender that did not pass. **Test** ([show me](bardo:show/settings/3d-scenes#settings-blender-test)) takes a few minutes, in three steps:

1. **It starts isolated**, and says its version.
2. **It tries to get out.** Bardo runs a script that tries every way out it knows: reading a file of yours, reaching the network, photographing the screen, starting a program and thirty more. Each one must fail. Some of these tries may make your antivirus say something: they are the test's own, and undo what they do.
3. **It draws a small map** on each graphics card and on the processor, and Bardo compares it with the one it should be.

**Do not copy anything until it ends.** Bardo counts whether your clipboard changes, without ever looking at what is in it, and cannot tell your copy from one the script made. If you did, it runs that step once more, then asks you to try again.

| What it says | What to do |
| --- | --- |
| Install Blender with its installer | Remove the one you have and install it with the `.msi` from blender.org |
| Blender did not start | Open it once by hand, then test again |
| Another program closed the place where Blender runs isolated | Close the other programs, or restart Windows. It is not a fault of Blender's |
| Something got out of the isolation | Update Windows and Blender and test again. Until it passes, Bardo does not use this Blender |
| The test map was not drawn right | Update the graphics driver and Blender |
| Something was copied during the test | Test again without copying anything |
| Nothing was copied since you signed in | Copy any text and test again: with nothing ever copied, changes cannot be counted |

After a change of Blender, Windows, the graphics driver or Bardo's own test, the page asks for the test again.

**Copy the report** puts the last test on the clipboard, in English: versions, each try, each card and its time. Your Windows user name is taken out of it.

<a id="device"></a>
## What draws

After the test, **Card or processor** lists what passed, with the time a small frame took. A card that did not pass is named below, with what to do. **Automatic** takes the first card that passed, and the processor only when none did. Pick one and only that one draws: when it stops working, drawing stops and says so. Bardo never puts the processor in its place, because what takes a card minutes can take the processor hours.

The choice and the result of the test stay here.
