---
id: data-and-keys
title: Where your data and keys live
group: reference
---

# Where your data and keys live

Bardo keeps everything on your computer, under your Windows account. There is no Bardo server and no Bardo account: what leaves the computer goes straight to the providers and networks you use, with your own keys and sign-ins.

<a id="database"></a>
## The database

Your channels, personas, products with their images and logo, templates, projects and their scripts, research, ideas, costs, jobs, posts and settings are in one database file, `%APPDATA%\Bardo\bardo.db`, and so are the questions you asked in the Guide with their answers: the last 50 conversations, until you delete them ([Your questions](ask-bardo.md#your-questions)). It holds no key, secret or sign-in. What Bardo reads from YouTube stays only as long as YouTube's rules allow ([Privacy policy](privacy.md#kept)).

<a id="projects"></a>
## Project folders

Each project has its own folder, under the base folder (`Documents\Bardo` unless you chose another in [Settings › Storage](storage.md)). Each video's media is in a folder of its own in it, under `Videos`: the narration, the images, the clips, imported files, the editor's preview copies and the rendered files. Media of videos made before project folders was in `%LOCALAPPDATA%\Bardo\projects`; Bardo moves it into the project folders by itself ([Moving media](storage.md#moving-media)). Media is large and belongs to this computer, so it stays out of a roaming Windows profile. Voice samples are a cache in `%LOCALAPPDATA%\Bardo\voice-samples`: only the newest are kept, and an older one is made again when you play it. A downloaded update waits in `%LOCALAPPDATA%\Bardo\updates` until it is installed; Bardo deletes it once it runs the newer version ([Updates](about.md#updates)).

<a id="exports"></a>
## Exports

Exports go to `Videos\Bardo`, one folder per project with a folder per network inside, holding the rendered file and its `metadata.txt`, where they are easy to drag into a network's uploader. Persona packages go wherever you save them, in Documents unless you pick another folder.

<a id="credentials"></a>
## Windows Credential Manager

Your API keys (the app's, and [projects' own](project-keys.md)), your networks' app credentials, the sign-ins of your connected accounts and of the [Higgsfield plan](api-keys.md#higgsfield-plan) are kept in Windows Credential Manager, readable only by your Windows account, under **Generic Credentials** with names that start with `Bardo/`. They stay on this computer: on another one, save your keys and credentials again, reconnect the accounts and sign in to the plan again. Removing a key or a credential, or disconnecting an account, deletes it from Credential Manager too.

<a id="logs"></a>
## Logs

Bardo writes what it does to `%LOCALAPPDATA%\Bardo\logs\bardo.log`, kept to a bounded size. Every line passes through the same masking as the screen: no key, secret or token is ever written to it. The background agent writes `agent.log` beside it. [Export diagnostics](about.md#diagnostics) gathers both to attach to an issue.

<a id="backup"></a>
## Backing up and moving

Back up from [Settings › Backup](backup.md): one `.zip` file with the database and, if you want, the project folders, made while Bardo is open. Bardo also backs up the database by itself every week to `%LOCALAPPDATA%\Bardo\backups`. The questions you asked Bardo go with the database; a settings file and a project package do not carry them. Keys, credentials and sign-ins are not in a backup, on purpose: after restoring on another computer, save them again and reconnect each account, as the tab lists ([Moving to another computer](backup.md#moving)).

To take keys, app credentials, preferences, personas, products and channels to another copy of Bardo without the rest, export a [settings file](backup.md#settings-file): it is encrypted with a password you choose, and you tick what goes in and what comes in.

<a id="source"></a>
## A copy built from source

Bardo built and run from its source code keeps its own data, apart from the installed Bardo: `%APPDATA%\Bardo Dev` and `%LOCALAPPDATA%\Bardo Dev` in place of the `Bardo` folders, and its own background agent task. Its keys and sign-ins are in Windows Credential Manager under its own profile. Its title bar shows **Dev**. Testing a change from source never touches the installed Bardo's database, and an older installed Bardo never opens a database a newer source build changed. Move settings between the two with a [settings file](backup.md#settings-file).
