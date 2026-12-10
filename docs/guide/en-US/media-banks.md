---
id: media-banks
title: Media banks
group: reference
place: settings/media-banks
tour: media-banks
---

# Media banks

[Settings › Media banks](bardo:go/settings/media-banks) holds the media banks a video's [dossier](dossier.md#media-pool) searches for pictures and footage under an open license, each with its switch and, for the banks that ask for one, its free key. [Show me the tab](bardo:tour/media-banks).

<a id="banks"></a>
## The banks

Each bank lists what it offers, the licenses its results come under and how Bardo keeps to its rules. **Search this bank** switches it on or off; **Search the banks** on a dossier's Media tab searches every bank switched on. **Test search** sends the bank one fixed word and says how many results it gave, or why it did not answer. **Open the bank's site** opens its home page. Searching is free.

- **Wikimedia Commons**: pictures and footage under public domain, CC0, CC BY and CC BY-SA. No key. Bardo names itself in every request and keeps to at most two requests a second, as Wikimedia asks.
- **Openverse**: pictures from open collections such as Flickr and Commons, under the same licenses. No key; Bardo keeps to one request a second, and only files on Flickr's and Wikimedia's hosts are offered.
- **NASA Image and Video Library**: pictures and footage that are works of the US federal government. No key. A result credited to anyone else is not offered. NASA's logos and insignia are never used as branding, and nothing may suggest NASA's endorsement.
- **Pexels**: photos and footage under the Pexels license. Needs a free key; Pexels allows 200 requests an hour, so a large search may use most of an hour's allowance, and past it Pexels sits out until the hour is over. Where its results appear, Bardo names Pexels with a link.
- **Pixabay**: pictures and footage under the Pixabay content license. Needs a free key; at most 100 requests a minute, and its answers are kept on this computer for a day, as Pixabay asks. Where its results appear, Bardo names Pixabay with a link. One of its pictures can be approved only once the [media review](dossier.md#media-review) has read it and seen no logo or trademark.

The banks that need no key are on until you switch them off; Pexels and Pixabay are off until their key is saved. A bank that answers *too many requests* is left out of the rest of that search, and Bardo waits as long as the bank asks before it searches it again. A switch travels in the [settings file](backup.md#settings-file).

<a id="keys"></a>
## Free keys

Pexels and Pixabay ask for a free key of your own: **Get a free key** opens the page where you sign up for one. Paste it and select **Save key**: Bardo keeps it in Windows Credential Manager, switches the bank on and sends the key only to that bank. **Remove key** deletes it and switches the bank off. A key is never shown again, written to a log or kept in a project; it travels in the [settings file](backup.md#settings-file) only when you tick it.

<a id="sent"></a>
## What a search sends

Each bank switched on gets the media terms you search with, as plain search requests with Bardo's name and version and, for Pexels and Pixabay, your key. **Test search** sends one fixed word. Bardo then fetches the results' thumbnails, a preview when you select **Preview**, and the file of a candidate you approve, only from the hosts Bardo allows for that bank (for Openverse, Flickr's and Wikimedia's; for Pexels, also Vimeo's). Like any site, the banks and the hosts of their files see your computer's IP address. Nothing of a video, a script, an entry or your files is sent, as the [privacy policy](privacy.md#shared) says.
