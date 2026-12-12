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

<a id="custom"></a>
## Custom banks

A bank Bardo has no adapter for can be described in a file and added under **Custom banks**: **Add a bank from a file** takes a YAML file (`.yaml` or `.yml`) or a JSON file (`.json`) with the same layout. The file says how to search the bank, where its key goes, where each part of a result is in the bank's answer, how its license values read and which hosts it uses:

```yaml
format: 1
name: Example Archive
version: 1          # raise it when the description changes
home: https://archive.example.org
kinds: [picture, footage]

search:
  url: https://api.archive.example.org/search?q={query}&page={page}&per_page={per_page}&type={kind}
  kind_values:
    picture: image
    footage: video
  key:              # optional; the key itself is typed in Settings
    in: header      # or: query
    name: Authorization
    prefix: "Key "

results: /items     # where the list of results is in the response
fields:
  id: /id
  title: /title
  author: /creator/name
  author_page: /creator/url
  page: /url
  thumbnail: /preview/small
  file: /files/original
  width: /width
  height: /height
  seconds: /duration
  licence: /license

licences:           # the bank's value: Bardo's code
  cc0: cc0
  by-4.0: cc-by-4.0
  pdm: public-domain

hosts:
  - api.archive.example.org
  - files.archive.example.org
requests_per_minute: 30
cache_hours: 24
```

- `format` is always `1`. `version` is yours: raise it when you change the description. `kinds` holds `picture`, `footage` or both; a bank that offers both needs `{kind}` in its search address and a word for each kind under `kind_values`.
- The search address is `https`, holds `{query}` where the term goes and may hold `{page}`, `{per_page}` and `{kind}`. Its host and every host a result's files and thumbnails are on must be under `hosts`, on the default port, and a result's pages must be there or on the `home` host: an IP address, `localhost`, a local name, a wildcard or a social network's host is never accepted, and nothing is fetched from a host the file does not list.
- `results` and `fields` are JSON Pointers into the bank's answer, which must be JSON. `id`, `page`, `thumbnail`, `file` and `licence` are required.
- `key` is optional: `in: header` sends it in the header `name` (with `prefix` before it), `in: query` adds it to the search address as `name`. The key itself is never written in the file: you type it in the bank's key field, and Bardo keeps it in Windows Credential Manager and sends it only with the bank's searches. A header such as `Host`, `Cookie` or `User-Agent` is refused, and so is a search address that holds a value for a parameter named like a key, token, secret, signature, auth, password or credential.
- `licences` maps the bank's own values (matched without regard to case or surrounding spaces) to Bardo's codes, written exactly: `public-domain`, `cc0`, `cc-by-4.0` and the other CC BY versions, and `cc-by-sa-4.0` and the other CC BY-SA versions, offered only while [ShareAlike licenses](dossier-settings.md#share-alike) are allowed. A value the file does not map is unknown and its result is never shown. Any other code, such as a NonCommercial license, `us-gov` or a bank's own license such as Pexels's, is refused when the file is added.
- `requests_per_minute` is optional (30 when missing, at most 600). `cache_hours` keeps the bank's answers on this computer for that many hours (none when missing, at most a week).

A file that is not one of these is refused with the reason and, where it can tell, the line. Unknown or repeated keys, YAML anchors, aliases and tags, several documents in one file and files over 64 KB are refused, so a file means one thing.

An added bank is off and marked **Not tested**. Its field shows its version, what it offers on which hosts and the license values it maps; select **Test search**, which shows the first results with the license each would be offered under (or how many a search would leave out, off the file's hosts or under a value it does not map), and once it finds results a search would keep, **Search this bank** can be switched on. Those licenses are the description's claim, not a bank's word Bardo checked: each candidate keeps the value the bank gave with the description's name and version, and the publish and upload reviews show what each value was read as. Adding a file whose `name` is the same as a custom bank's replaces it: the new version is off and is tested again, and its key stays only if the new version sends it to the same search host the same way; otherwise it is removed, so a description cannot send your key somewhere new. A built-in bank cannot be replaced. **Remove bank** deletes the description and its key; what was already approved keeps its license record. Custom banks are not looked up by **Check the pages again**. A description travels in the [settings file](backup.md#settings-file) switched off, and its key only when you tick it.

<a id="sent"></a>
## What a search sends

Each bank switched on gets the media terms you search with, as plain search requests with Bardo's name and version and, for Pexels and Pixabay, your key. **Test search** sends one fixed word. Bardo then fetches the results' thumbnails, a preview when you select **Preview**, and the file of a candidate you approve, only from the hosts Bardo allows for that bank (for Openverse, Flickr's and Wikimedia's; for Pexels, also Vimeo's). Like any site, the banks and the hosts of their files see your computer's IP address. Nothing of a video, a script, an entry or your files is sent, as the [privacy policy](privacy.md#shared) says.
