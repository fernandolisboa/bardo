# Changelog

What changed in each version of Bardo, newest first. Each version is a
[release on GitHub](https://github.com/fernandolisboa/bardo/releases) with the
installer, and its notes there are the section below with its Portuguese
counterpart. From 0.7.0 on, every entry is also written in Portuguese in
[`CHANGELOG.pt-BR.md`](CHANGELOG.pt-BR.md), under the same version heading and
with the same issue numbers; `cargo test -p xtask` checks that the two match.

## Unreleased

### Clips

- **Cancelling a clip job cancels its clips at the provider** (#291):
  clips that Higgsfield's API or BytePlus ModelArk have not started are
  cancelled there and leave Costs, since they are not billed. A clip
  already being made, or sent to a provider that cannot cancel (Kling,
  Google, the Higgsfield plan), keeps its cost, and **Retry** picks it
  up without paying again. Before cancelling, Jobs says how many clips
  were sent and what will still be billed. Bridges work the same way,
  and so does **Stop waiting** on a performed take.
- **A clip already paid for is fetched, not bought again** (#297): when a
  cancelled job, or one that could not download its clip, left a paid
  clip behind and the scene still asks for that same clip, Animate says
  so and offers to fetch it at no new cost. A new clip, with its price
  on the button, stays one click away. With the image, motion prompt,
  model, length or references changed, Animate makes a new clip as
  before.
- **Retry fetches a clip another stopped job already paid for** (#751):
  retrying an older clip job sent a scene again even when a job
  cancelled later held that very clip, paid for. It now fetches that
  clip, with no second request or cost, and the budget question counts
  only what is left to pay. A scene changed since is sent as before.
- **A follow-on already paid for is not bought again when the scene
  before gets no new clip** (#763): a follow-on that waited for another
  job was sent, and paid for, when that job was cancelled or failed,
  even if a stopped job held that very clip. It now stays unsent, its
  scene says why, and Retry fetches the paid clip.
- **A clip can continue the clip before it** (#494): with Gemini
  Omni, **Start from the previous scene** has a second option, **and
  continue its clip**. The clip goes on from the last seconds of
  the clip before instead of its last frame, so the movement carries on
  too, and only the new seconds are kept. Google does not say whether it
  also bills the part it is sent, so the scene shows the price as **up
  to**, budgets count that, and Costs keeps what Google reports. Off by
  default; Google refuses it in the European Economic Area, Switzerland
  and the United Kingdom. The privacy policy says what is sent, so Bardo
  asks you to accept it again.
- **A long camera label no longer squeezes its value** (#773): in a
  scene's camera lines, a value the label leaves too little room for now
  takes a line of its own under it, instead of wrapping a few letters to
  a line.
- **Every reference left out of a clip keeps its reason** (#1036): **References**
  lost the reason of a clip that starts or ends on an exact frame, and the
  names after it.
- **A recurring object goes with a clip as an object** (#1049): the
  picture of a recurring object was sent to the clip's model as the
  reference of a person, under **References** too. It now goes as what
  it is, in scenes already drawn too.
- **A clip waiting for your review says when it is a draft** (#1036,
  #1049): only the clip in use had the **Draft** mark. The line with a draft's
  prices no longer runs past the panel, and neither does the question of
  the product's check on a clip, which took its ⓘ out of reach.
- **Three texts that said something else** (#1049): a mix below a network's
  target was said to be above it, and now the review says how much the
  render changes it. A button no longer reads "up to under $0.01". An end
  card with no picture yet no longer says its picture shows an older
  design, and a picture out of date is no longer "not composed yet".
- **A missing key names the model it is for** (#1049): without an OpenAI key,
  **Generate images** on a model of OpenAI's said the key was for the model
  that writes scenes; it now says it is for the picture model.

### Highlights

- **Source videos and their credit** (#705): a new place, Highlights,
  keeps the long videos you will take highlights from, for the open
  project and for No project. Choose a video file or drop it on the
  screen: Bardo knows it in moments and copies nothing, and finds it
  again with Locate… when it moves. Paste the original's link and the
  author and title come from YouTube, TikTok, X or Vimeo; the file's own
  tags fill what the link does not, and what you type is never
  overwritten. A project package carries sources with their credit and
  without their files. The privacy policy says what a pasted link sends.
- **Reading a source video** (#706): a source has a Transcript tab. Read
  the video writes down what is said and who says it, notes laughter and
  applause, and finds where the shot changes. You see how much sound is
  sent, to whom and what it costs before anything leaves the computer,
  and the picture never does. A long video goes in parts that are kept as
  they are answered: stopping, a lost answer or reading more later pays
  only for what is missing, and the same file is never paid for twice.
  Search the whole transcript, press any word to play from it, name the
  people and join two that are the same. The reading uses the provider
  picked under Transcription; Google tells who speaks and not the sounds.
  The privacy policy says what is sent.
- **Finding the highlights** (#707): once a source is read, its new
  Highlights tab suggests its best moments. Say how many, how long and
  what to look for, and see what is sent and what it costs first. Every
  highlight starts and ends between words that were said, within the
  length you asked for, and has a title, an opening line and why it was
  chosen. The decision engine scores each one from 0 to 100, and without
  its key they come unscored. Play each, move its start and end by a word
  or a sentence, and keep or discard it. Looking again leaves alone what
  you kept, changed or discarded. You can also mark a highlight by hand,
  free and with no key, over the words or with the player. A credit still
  empty is filled with the show or the people heard. Templates has a new
  kind for the search, and the privacy policy says what is sent.
- **The cut of a highlight** (#708): groundwork for making the videos,
  with nothing on screen yet. Bardo can copy a highlight out of a long
  video without encoding it again, with 20 seconds to spare on each side,
  and cut it in the editor with its picture and its voice tied: splitting,
  trimming, removing or reordering a stretch moves both, and undo brings
  both back. Captions, the word being said, snapping and the music's
  ducking follow what is said in it. Everything else opens, edits and
  renders as before.
- **A video of a highlight** (#709): every highlight you kept has Make
  video. It becomes a vertical video of the source's channel, or a loose
  one, with its captions and the source's voice, and goes through four
  stages: Highlight, Edit, Render and Publish. It costs nothing when the
  words were already read; when they were not, you see what hearing them
  costs first, or make it without captions. The video keeps its own copy,
  so it works on when the source or its file is gone. It credits whomever
  the source does, in the post's text and over the picture for the first
  5 seconds, and on a closing card if you want one; each place can be
  switched off, and a video can hold a credit of its own. Correcting the
  source's credit reaches its videos and marks what carried the old one.
  The posts are written from what is said in it. Templates has a new kind
  for them, and the privacy policy says what is sent.
- **A frame placed by hand stays once Bardo finds who speaks** (#1039):
  placed in the editor before Bardo had looked at the video, it was lost
  when the look ended. It now stays in the first shot of the highlight.
- **The frame follows who speaks** (#710): in a vertical video made of a
  highlight, each shot is framed on the person who is speaking, and the
  frame glides after someone who moves. It is worked out on your computer,
  at no cost, while the highlight is cut. In the editor, select the clip
  to see the whole picture with its faces: click another face, drag the
  frame, or center it, shot by shot, and undo it like any edit. With no
  face to follow, the frame stays in the middle. Any clip in 9:16 can also
  show its whole picture over a blur of itself, instead of bars. For
  videos made before this, press Look for who speaks in the Highlight
  stage.
- **Make every highlight you kept, at once** (#711): Make N highlights…
  asks once how far to go (ready to edit, rendered, or rendered with posts
  written), the shape, the frame, the credit and the captions, and shows
  what all of them cost and how much disk they take. Each then goes on by
  itself: one that cannot says why and leaves the others alone, and closing
  Bardo in the middle loses nothing and pays for nothing twice. The videos
  stand side by side on the source, to play one after the other, marked To
  watch until you have. Nothing is uploaded. Bardo remembers each channel's
  options, and you can save others under a name; the settings file takes
  both.
- **Schedule the posts of all your highlights from one review** (#712):
  Schedule… lays the finished videos of a source over the days ahead, with
  the accounts, how many a day, the times, the first day and the order you
  pick, and you change or take out any of them. One review then shows every
  post, what is left out and why, what each network still takes and what X
  bills, and one confirmation sends or schedules them. YouTube publishes at
  the time by itself, Bardo or the background agent posts on Instagram and
  X, and TikTok gets drafts as its inbox has room.
- **Text and rhythm of a highlight** (#713): the form that makes them all
  and a new Text and rhythm tab in the editor add an opening line for the
  first 3 seconds or all along, a progress bar, the channel's mark in a
  corner and an end card with the channel's name and where the whole
  video is. They cover the words on your list, with a tone in the sound
  and asterisks in the captions and the posts. They shorten long pauses,
  leave out filler words from a list per language that you can edit, and
  open on the strongest line. Each is a switch you can turn off later,
  and the rest of the cut stays. TikTok's file goes without the mark and
  the end card, which TikTok does not take from apps. The word lists go
  in the settings file.
- **Voice and soundtrack of a highlight** (#714): the form that makes them
  all and a new Sound card on a highlight's own stage clean the voice of
  noise, music and echo, or say it in a narrator's voice, for everyone or
  for one of the people heard. The price is shown first, and no cut or
  caption moves. Every voice made is kept, and going back to any of them,
  or to the one filmed, is free. A changed voice turns the
  synthetic-content disclosure on in the upload review, where you may
  turn it off. A soundtrack, imported or composed once from a line you
  write, goes under as many highlights as you like and lowers while
  someone speaks. The privacy policy (version 29) says what goes to
  ElevenLabs or Google for this.
- **A narrated opening and closing for a highlight** (#715): a narrator of
  yours says one or two sentences before a highlight, after it, or both:
  a context, a question or your channel's view. Bardo has it written from
  what the highlight says, or you type it, and you read it before it is
  voiced unless you tick to go straight on. It says when a text names
  something the highlight does not. The picture behind is held, blurred or
  playing muted, the source's sound is silent under it, and the captions
  show it. Both prices are shown first. A narrator with a realistic voice
  turns the synthetic-content disclosure on in the upload review. The
  guide says what YouTube, Instagram and TikTok ask of reused videos, and
  why this is the option that answers them. The privacy policy (version
  30) says what is sent.
- **Highlights in what is seen, and from a YouTube link** (#716): besides
  what is said, Bardo can look for highlights in the picture, such as a
  goal, a fall or a reaction. Google's Gemini watches a small copy of the
  video, which is removed afterwards, and its moments join the other
  suggestions with a score. Nothing has to be read first, so a video
  where nobody speaks, or with no sound, now works too. Paste the link of
  a public YouTube video and the suggestions come before you have the
  file: Bardo downloads nothing, and making a video asks for the file and
  plays one moment in it, so that you can set how far its times are from
  the link's. The privacy policy (version 34) says what is sent.
- **More frames for a highlight** (#717): a vertical highlight can show two
  windows of its source, two people one above the other, or the camera of
  a stream or lesson above its screen. With *Two windows where they fit*,
  Bardo uses them in the shots that ask for it, from the people and the
  camera it finds on your computer. In the editor each shot takes one
  window, two people, or screen and camera, and you drag both windows over
  the picture, split the frame elsewhere or swap them. Captions sit
  between the two. *Closer on strong lines* brings the picture a step
  closer while the sentences that carry the highlight are said. Both
  start off, and the highlights you already made look as before.
- **Highlights in another language** (#718): show the captions of a
  highlight translated into English, Portuguese, Spanish, French or
  German, in place of what is said or under it. Each sentence keeps its
  time and stays with its sentence when you edit the cut, and you can
  correct any line. *Dub it* goes further: everyone speaks the other
  language in a voice like their own, made by ElevenLabs, and the
  highlight stays as long. Its price is by the minute and high, so it
  shows apart from the rest before you confirm; the voice as filmed is
  one free click away, and the synthetic-content disclosure starts on.
  Posts, the credit and a narrated opening written afterwards follow the
  language. The ElevenLabs key needs the Dubbing permission. The privacy
  policy (version 40) says what is sent.
- **A channel's first batch starts with its opening line and shorter
  pauses** (#864): Make N highlights… opens with the opening line on
  screen for the first 3 seconds and long pauses shortened, both free,
  instead of with every extra off. Switch them off there or later in the
  editor. A channel that already made a batch keeps the options it used
  last. Pauses are left alone when a highlight was found in what is
  seen, since the moment may be in them. Make video on a single
  highlight does the same until the channel makes its first batch.
- **Publishing a long highlight no longer asks for a narration or scenes**
  (#909): a highlight has neither stage. Its Chapters card now says how to
  type the times in the description yourself, and its thumbnail's
  Background offers what a highlight can have, a drawn one.
- **Suggested moments come first, and Enter goes through them** (#879):
  while a source has moments to decide on, they stand before the videos
  made of others. **Keep** or **Discard** by keyboard moves on to the same
  button of the next one, and after the last to **Make N highlights**.
- **A video filmed in one shot can be watched for highlights** (#540):
  finding highlights by what is seen failed with a media error on a
  stretch whose picture never cuts, such as one person talking to a fixed
  camera, and so did learning a style from such a video.
- **A source video stops when you leave it** (#1036): it kept playing, with
  its sound, after you opened another place.
- **Where a batch's posts are follows them** (#1054): with the videos
  made on screen, a post cancelled in Jobs stayed there as scheduled, and
  one on its way never said that it arrived, until you left the place and
  came back. Each now changes as it happens, and so does the line that
  counts them.
- **When a waiting draft goes is the same everywhere** (#1054): a TikTok
  draft past the five of a day said in Jobs that it waited for an hour
  from now, which is only when Bardo looks for a place again. Jobs now
  says which limit it waits for and when a place frees, as Publish does.
- **Times across a change of the clocks** (#1054): the review of several
  posts put today's distance from UTC on days after the clocks change. It
  now names the time zone alone.
- **A wrong time is not promised** (#1054): with a date that cannot be
  read, the form of a run ahead still said that the post would go at the
  last right one. That account now leaves **What gets posted** until its
  date is right.
- **A Reel or post on its way survives the computer's sleep** (#1054):
  when the computer slept while Instagram or X was still processing the
  video, Bardo woke up, gave the post up and left it unpublished. It now
  goes on and publishes it, still only once. Awake more than 15 minutes
  after a scheduled time, it leaves the post to you, as it says it does.
- **The first clip of a cut can be pulled out at its start** (#1056):
  dragging it to before 0:00 did nothing, so the spare seconds a highlight
  keeps before its start were out of reach. What you drag now comes back,
  with its picture, its voice and its captions, as far as the file goes.
- **Going back to two windows brings back the whole shot** (#1056): with
  *Two windows where they fit* on, *One window* changed a shot where two
  people take turns as a whole, but *Two people* then changed only the turn
  under the playhead. Each now changes the whole shot.
- **The note about footage put in a highlight says what happened** (#1056):
  it said that the narration and the captions had stayed where they were,
  while a highlight's clips take theirs with them and only the music stays.

### Captions

- **Captions of a vertical video clear the networks' own text** (#783):
  in 9:16, the Clean and Boxed styles sat at the very bottom, where
  TikTok, Reels and Shorts write the account and the description. They
  now sit a quarter of the way up, as Punch already did, and long ones
  keep away from the buttons on the right. The editor shows them there
  too. Videos in 16:9, 4:5 and 1:1 look as before. Files you already
  rendered are not marked out of date: render one again to move its
  captions.

### Script

- **Write the script yourself** (#983): beside **Generate script**, **Write
  it myself** opens the page empty to type or paste a text of your own. It
  needs no key and costs nothing. The first **Save** makes the script, and
  from there it is one like any other: how long it runs, the checks when you
  ask for them, the narration, running ahead. A script generated later
  waits beside yours until you accept it. An ad still needs its brief
  confirmed first.
- **The script is a page to read** (#903): at a reading size, one sentence
  of the narration to a line, with the checks beside it. What a note points
  at is marked in the text; click the note to go to the sentence, or the
  sentence to see its note. A note whose words you changed says so. How
  long the script runs stays under the text. The line breaks are only
  shown: opening a script never changes it. **Music** and **Other
  languages** are now tabs of the stage, and a tab says when something in
  it waits for you. In a narrow window the text comes first and the checks
  are under it.
- **Script edits you did not save are no longer lost** (#951): opening
  another video, or closing Bardo, dropped them without a word. They now
  stay with their video, marked **Not saved**, until you save or discard
  them, and so do the note of what should change and your edits of the
  music prompt. If the script is replaced meanwhile, the page says so and
  shows both. Writing the music prompt again and **Generate music** wait
  until its edits are saved or discarded.
- **Ctrl+Z brings back script edits you discarded** (#955): **Discard
  changes** dropped them for good. The keyboard is in the text right after
  it, so undo works at once, until you open another video.
- **The cost question no longer outlives the script it was about** (#955):
  with a note in **What should change**, editing the script left
  **Continue anyway** on screen, and pressing it did nothing. The question
  now closes when you edit, and the line under the note says to save first.
  In a narrow window it also comes into view when it opens, instead of
  waiting out of sight above the script.
- **The question past a video's cap adds up** (#978): it said what the step
  costs and a rest that held the step for some and not for others. It now
  says what the step adds and what is left of the video besides it, the
  same way for every step. On Scenes and Clips it also names its step and
  its scene, so another scene on screen does not mislead you.
- **A step that costs nothing no longer asks because of the cap** (#978),
  such as scenes planned on your Claude plan. It does not stop a run ahead
  or hold an AI check either. A step whose price is not known still asks.
- **The page follows the caret** (#955): with a new version waiting above
  the script, what you typed at the end was below the window's edge.
- **A Short and a long video are written differently** (#852): a Short's
  script opens inside the story, holds one idea, turns and stops on the
  line that lands. A long video's makes a promise, opens each question
  before it closes the last, brings something new every one to two minutes
  and delivers what the title promised. Before, both were asked for the
  same thing in another length. A project with its own length is written as
  a Short; ads keep their own template.
- **Scripts are asked for in words that are easy to say** (#852), without
  the stock phrases and figures of speech that sound machine-made: what the
  script check looks for is now asked of the writer first.
- **A new script does not open like the last ones** (#852): the writer is
  given the first words of the channel's last videos, the ones the variety
  notice compares with. The privacy policy says so, so Bardo asks you to
  accept it again before using YouTube.
- A script template you never changed moves on to the new default. One you
  edited stays, and can place `{{script_shape}}` and `{{past_openings}}`
  (#852).
- **How long a script will run shows before its narration is paid for**
  (#853): beside the word count, about how long it runs and what the video
  aims at, as you type. A script a quarter or more outside that gets a
  warning on Script and above the narration's price that says by how much.
- **Narration says when no check read what the script states** (#853): a
  video with no confirmed entry in its dossier has nothing to be checked
  against. Ads and videos marked only as fiction are left out. Neither
  line holds anything back, and a run ahead lists both with what is unseen.
- **Say what should change before writing a script again** (#854): beside
  **Regenerate**, a field takes up to 500 characters. The writer then gets
  the script as saved with your note, and the new one waits for review with
  the note on it. An ad still states only its brief's claims, and it works
  for a version in another language too. The note stays if the writing
  stops, and an empty field asks for a whole new script, as before. The
  privacy policy says what is sent, so Bardo asks you to accept it again
  before using YouTube.
- **The music prompt and the thumbnail are written from the script**
  (#855): both were written from the title and the angle alone. The music
  prompt now says where the music lifts, holds back and settles, at the
  times of the narration once there is one. The thumbnail starts from the
  strongest concrete image or fact in the script, without giving the
  ending away. The price of each counts the script, about a cent more for
  a long video. In each template, the part you never edited (instructions
  or prompt) moves on by itself and the one you edited stays; a prompt of
  yours gets the script once you place `{{timed_script}}` (music) or
  `{{script}}` (thumbnail) in it. The privacy policy says what is sent, so
  Bardo asks you to accept it again before using YouTube.
- **The music prompt's buttons are on only when they do something** (#1019):
  **Save** and **Discard changes** stay off until the prompt changed.
- **A sentence no longer ends after "Dr."** (#1050): the full stop of a
  title, an initial or an abbreviation (*Dr. Voss*, *J. Hall*, *5 p.m. on
  Monday*, *Sra. Lima*, *p. ex.*) was taken for the end of a sentence, so
  a scene, a caption or a take could start between *Dr.* and the name, and
  the checks and the prompts counted one sentence too many. They all cut
  sentences by one rule now, in English and in Portuguese, and a sentence that does end on an abbreviation still ends there. Scenes,
  captions and takes already made stay as they are, and the notes of
  checks already made stay on their sentences.

### Narration

- **The narration shows its wave** (#904): beside the play button, with
  what was played filled in, so the pauses and how much is left are seen.
  A click or a drag on it goes there; with the keyboard, Space plays and
  the arrows move 5 seconds. The words follow, and the word being spoken
  comes into view. The open notes of the narration check are marks over
  the wave: picking one plays from its moment and shows its note.
- **Only one thing plays at a time** (#904): starting a voice sample, a
  track, a preview or the narration pauses what was playing before it.
- **A voice that Eleven v4 refuses says so** (#1078): the narration failed
  with "an answer Bardo does not understand". It now says that the model
  does not take this voice, and to pick another voice or another model.

### Scenes

- **A filmer for scenes written as HTML** (#740): groundwork for custom
  scenes, with nothing on screen yet. Bardo can read a page a text model
  wrote, refuse what it does not know, and film it with the Edge, Chrome,
  Brave or Helium already on the computer: no window, no network, none of
  your browsing data, and nothing left behind when it ends.
- **States of a scene are no longer cut in the table** (#535): a longer
  one, such as *Words changed* or *Failed custom*, goes on to a second
  line, as does the count of serious notes under it, and the review of a
  render says that the values no entry of the dossier backs may be in
  custom scenes too.
- **The amount of *Plan again* is no longer cut in a narrow window**
  (#535): with the scenes out of date and pictures missing, *Generate
  images* beside it folds to its icon and its amount.
- **A version says *Check the cues* only where a cue moved to another
  word** (#535): a version in the same language marked every composed scene,
  also those said with the same words.
- **A declined picture no longer makes the next ones look almost free**
  (#535): a provider bills a picture it declines for its words alone, and
  Bardo took that for the usual price, as in *Generate 5 images · under
  $0.01*. The price now follows only pictures that were drawn.
- **A question about a paid step shows with its buttons** (#535): asked
  from an open notice of Scenes or Clips, as by *Draw them again* over
  the video's cap, it had no room under the notices, and *Continue
  anyway* and *Cancel* stayed behind the table. The notices now fold, and
  in a small window the details over the list go away and the rows give
  the question the height it needs.

### Channels

- **A channel's graphics are yours to set** (#504): **Graphics**, on a
  channel's form, holds the colours, the type, the corners and the line
  weight its composed scenes are drawn in, with a sample scene drawn as
  you change them and a warning where a colour reads poorly. Three new
  kinds of type join Poster: Clean, Editorial and Technical. Saving
  composes the scenes of the videos that follow the channel again, for
  free, after saying how many.
- **A published video keeps its graphics** (#504): exported, uploaded or
  linked to its post, a video keeps the graphics it went out with,
  whatever the channel changes later. **Follow the channel's again**, in
  the video's settings, drops them. A loose video holds graphics of its
  own there.
- **A learned style suggests graphics** (#504): the colours and the kind
  of type seen in the reference videos' on-screen text join the
  suggested settings, for a channel or a loose video.
- **A notice when a channel's videos are too much alike** (#476): the
  Overview and the upload and export reviews say when a video repeats
  most of what its channel's last videos do: script template, length,
  number of scenes, look, first words of the script and of the title,
  thumbnail, mix of scene kinds and music. Each name goes where it is
  changed. Bardo compares what it already holds, with no AI and no cost,
  and blocks nothing; the limit and how many videos it looks back on are
  in **Settings › Dossier**.
- **A pacing check of the cut** (#475): the editor and the render review
  list where the picture stays the same for too long, with when each
  stretch starts and how long it lasts; a click puts the playhead there.
  Clips that play, motion on stills, transitions and the elements of a
  composed scene count as changes. The limit is 5 seconds in a Short and
  10 in a long video, both in **Settings › Dossier**, or the median shot
  of the learned style in use. It runs on this computer, costs nothing
  and blocks nothing.
- **Motion on stills with depth** (#480): what is near in a still can move
  a little more than what is far, on any zoom or pan. A switch in the
  editor for each still, and **Depth** beside the strength in a channel.
  On for new channels, off for the ones you have, so their cuts stay as
  they are. Styles with thin lines or flat areas (pixel art, flat, 2D
  cartoon, chalkboard, pencil, ink, manga, comic) stay without it unless
  you turn it on. Depth is read on this computer, once per still, at no
  cost; these stills take about 2 to 3 times as long to render.
- **Why a channel cannot change projects reads as a list** (#880): in
  **Move to another project…** the warning broke to one letter a line
  beside its reasons. The reasons now stand under it.

### Editor

- **The crop window follows a quick hand to the picture's edge** (#1095):
  dragged out of a 9:16 preview in one fast move, it stopped short of the
  edge. So did the two windows of a highlight.
- **The note for an AI bridge is kept** (#1013): what you typed for the
  model was lost when you opened the bridge of another cut or closed the
  editor. It now waits on its cut, also after another video, another project
  and a restart, and is in the field when you open that bridge. If the cut
  is gone, the editor shows the note, to copy or discard. A click on the
  field now keeps the keyboard in it: the letters typed after it used to run
  the editor's shortcuts, and could split a clip.
- **Footage map** (#477): long footage read as text. **Open the map**,
  under a video file you imported or declared, lists its moments, each
  with its time, a picture and what is said. Search by words, mark a
  stretch by moments, by words or by two points in the player, and **Add
  to the cut** puts it on the video track already trimmed, in one edit
  you can undo. Reading the speech is paid, with the price shown first;
  finding only the changes of shot is free and sends nothing. What is
  read is kept with the file and travels in the video's package. The
  recording a narration was taken from can be brought into the media,
  with its own map. The privacy policy says what is sent, so Bardo asks
  you to accept it again.
- **Excerpts for commentary** (#479): footage of someone else's work that
  your narration comments on can be declared as **Commentary or
  criticism**, with the work it is of. It goes on the cut in excerpts you
  pick on its map, over the voice or in a pause made for it, and each says
  which sentences comment on it and what it is for. The editor and the
  reviews show how much they take and how much you comment, and say when
  one has no sentence, no purpose or passes a limit. The limits are
  Bardo's own, yours to change in Settings › Dossier, and nothing is
  blocked. A new narration keeps your excerpts, ready to put back. Each
  export writes a record of them, `excerpts.txt`, and **Save the record…**
  under Credits writes it for an upload.
- **Excerpts play their own sound** (#752): an excerpt in a pause is now
  heard, and one over the voice is when you turn on **Play its sound**.
  Each has a level, and the video track's header has one level and mute
  for all of them. The music ducks under them, the render's loudness
  counts them, and the record says which are heard. Excerpts already on
  a cut stay silent until you turn theirs on.
- **The whole timeline in view** (#877): the captions, video, narration,
  music and effects tracks share the timeline's height, so none is cut
  off in a small window. Drag the timeline's top edge for taller tracks;
  a double-click takes it back. The tools stay on one line, with the last
  ones under **⋯** when the window is narrow, and zooming keeps the
  playhead in place. A scene with no picture yet says **To compose** or
  **No clip**. With nothing selected, the panel is about the whole cut:
  its length, its finish and its captions' style. The **Caption styles**
  tab, which never opened, is gone. Footage added before other clips says
  that only the video track moved.
- **The editor's tour keeps the keyboard** (#877): after its first step,
  ← → and Enter moved the playhead instead of the tour.

- **The editor works with the keyboard alone** (#1016): **Tab** passed
  over every button of the editor. Now it reaches the top bar, the bin,
  the player, the timeline's tools and tracks and the whole inspector,
  one stop for each group of buttons, with the arrows inside; Enter or
  Space presses, an icon says its name beside the ring, and Esc gives
  the keys back to the tracks. **Ctrl+←** and **Ctrl+→** select the item
  before or after, **↑** and **↓** change track, and the timeline's top
  edge and the footage map take the arrows too. The next cut suggestion
  is **N** now, not Tab. The lists of videos, the projects in the
  switcher, the highlights found, the colors and backgrounds to choose
  and the guide's **On this page** are reached the same way.
- **The editor says when a clip is found media** (#535): its card
  showed a prompt that is not used, and its details said it had no image.
- **The preview of a clip longer than its film starts where it should**
  (#536): a clip stretched past the end of its film could start past that
  end too, and showed nothing.
- **The ring is never lost in the editor** (#536): when the button you
  pressed goes away, as on a clip removed, the keyboard goes back to the
  tracks.
- **Long videos open and change stage in a moment** (#536): the captions of
  a 40-minute video were read against the whole narration, one by one:
  Scenes, Edit and Render took up to ten times as long.
- **Cut suggestions ask about the budget in words you can read** (#536): on
  the light themes the question came out pale on the editor's dark panel,
  and its month's line ran out of it.
- **The pacing check lights the stretch you picked** (#536): its row in the
  list stayed as it was.
- **A file refused on import says why where you look** (#536): the reason
  came under the fold of the media panel.
- **The same model on two routes can be told apart in a bridge** (#536):
  when a video model is offered by its maker and on the Higgsfield plan, each
  one says whose it is.
- **Help works over the editor** (#536): with the Guide open there, its menu
  and the card of shortcuts open, and Ctrl+F1 too.

### Ads

- **Cut a product out of its photo** (#300): **Cut out**, under a photo in
  the product's images and in the inspector of a product shot, takes the
  photo's background away so the product stands on the ad's backdrop. It
  runs on your computer, for free and with no key. You see the cutout
  beside the card and choose; Bardo suggests the card when something in
  the cutout looks wrong. Every color is the photo's own, and your file
  is never changed. The first cut downloads the model, about 90 MB, once.
  It works for a product alone and whole in the photo, on a plain surface
  or against a wall.

### Products

- **Deleting a product says all that goes with it** (#1037): the question
  named its images and logo only; its concept image, sheet, audiences and
  ad angles go too.
- **A refused deletion stops saying so once the drawing ends** (#1037):
  *A concept image is already being drawn for this product* stayed there
  with nothing being drawn any more.
- **A photo goes to a provider without what the camera wrote in it**
  (#538): a product's photo up to 3.5 MB, and a small photo used as a
  reference, went as they came, with the place they were taken when the
  phone had noted it. They are now rewritten first, and one that cannot be
  rewritten is not sent; your file stays as it is. The copy of a reference
  video sent for its analysis loses its place too.
- **What research needs is said whole** (#538): with a plan first and no
  key, the product sheet says that research on the web needs its
  provider's key, and that the rest can be written on the plan.

### Learned styles

- **A linked copy no longer offers Refuse again** (#1037): under **Names
  kept out**, the button of a copy that only follows its original did
  nothing but say so.
- **A refused address or name goes when you type again** (#1037): what was
  wrong with the last one stayed under the field, even with the field
  empty.
- **A waiting text stays open while you take a name out of it** (#1037):
  it closed at the first letter typed over the name, and the rest of what
  was typed went nowhere.

### World

- **A double click on "Keep the new one" keeps a pose once** (#1037): the
  second click asked for it again, and the page said that the picture was
  no longer there, though it had been kept.

### Backup

- **A restore no longer waits for a job nobody runs** (#294): after Bardo
  closed in the middle of a job, a restore could be refused for up to 30
  seconds because of that job, though nothing was running it any more. It
  now starts at once. The weekly automatic backup no longer holds a
  restore back either.

### Projects

- **Esc closes the project list after an import** (#1039, #1048): once an import
  started from the list, the keyboard was nowhere and Esc did nothing. The
  list's search now takes it.
- **Another network's post opens from its top in Publish** (#1049): it
  opened as far down as the last one was left, with **Review upload** out
  of sight.
- **Text you did not save is kept on every stage** (#953): a scene's
  prompts, a take's prompt, an ad's brief, end card and texts for the ad
  manager, each network's post, the thumbnail's text and prompt and a
  chapter's name were lost when you opened another video or closed Bardo.
  They now stay with their video, marked **Not saved**, until you save or
  discard them, and the stage says so on the strip. If the saved text is
  written again meanwhile, Bardo shows both. Text whose scene, take or
  chapter is gone goes to no other: a notice keeps it to copy or discard.
  Confirming an upload waits while the post on screen is not saved, and
  so does drawing or animating a scene whose prompt has edits. In high
  contrast a field that takes no typing is easier to read, and in a
  narrow window the Script stage's tabs are no longer cut.
- **A composed scene's form keeps what you did not save** (#957): what
  you typed and picked in it was lost when you looked at another scene or
  video, or closed Bardo. It is now there when you come back, marked
  **Not saved**, even when it does not read well yet. Pick another kind
  for the scene and the form waits for **Composed**; plan the scenes again
  and a notice keeps its texts, to copy or discard. Also: on Publish, the
  row of a network with edits says **Not saved**, and *Write all again*
  counts them; **Run ahead** names the stages whose edits it will not
  read; a camera line you edit keeps its name; and an edit on Clips no
  longer holds the chat's image edits, nor one on Scenes its clip edits.
- **Go on says the words it goes by** (#978): when you changed what a custom
  scene must show after its writing stopped, **Go on** wrote the former
  words without a word about it. It now says so, and **Write custom scenes**
  starts such a scene over from the new ones.
- **A custom scene keeps what you did not save** (#958): **What it must
  show**, and a change you were asking for, were lost when you looked at
  another scene or video, or closed Bardo. Each is now in its field when
  you come back, marked **Not saved**. A change stays with the version it
  was typed for, and if that version goes, a notice keeps the words, to
  copy or discard; so does planning the scenes again. Pick another kind
  over a new custom scene and the text waits for **Custom**. **Write
  custom scenes**, **Go on** and **Write the change** wait while what the
  scene must show has edits.
- **Bardo can take a video's next steps by itself** (#506): **Run
  ahead…**, in a video's header, goes through the dossier and the script
  while you do something else. You choose the last stage, whether to
  research the topic and write the story bible first, and whether
  flagged statements stop it; the form shows what it would cost, where
  it would halt and what may go wrong, and starts only once you accept
  that. It stops wherever it would have to ask you: at the video's cap,
  a budget, a model with no price, a failed or cancelled job, a step
  that would replace your work. It never sends a lost answer again and
  goes on after Bardo is closed and opened. Everything it wrote or
  confirmed is marked **Unseen** and listed until you look.
- **Run ahead now goes up to the clips** (#507): after the script, Bardo
  can narrate, plan the scenes, draw them, animate them and put the
  clips it made in their scenes. It never puts anything in place of a
  picture or a clip in use, leaves alone what already waited for you,
  and saves nothing to your World. When some scenes could not be made it
  halts, and **Continue** makes only those. With a model that makes
  drafts first, choose whether to stop at the drafts or carry on to the
  finals. The unseen list shows small pictures and takes a whole stage
  off at once.
- **Run ahead now goes up to the render** (#508): after the clips, Bardo
  checks the cut and renders a file for every account of the channel, or
  for every network when the video has none. A network that a check
  blocks is left without a file, and Bardo says which and why; it halts
  when all of them are blocked or when the cut shows clips whose file is
  missing. A render that stopped goes on only when you press
  **Continue**. The files are listed as **Unseen** with what their checks
  warned of, and the list says when you never opened the cut in the
  editor. A highlight can run ahead to its render too.
- **Run ahead now goes up to Publish, without posting** (#509): Bardo
  writes the post texts when the video has none and exports a folder for
  each network. A text over its network's limit, or with no room for its
  credits, keeps only that network out: the others are exported, and
  Bardo halts and says which. It never acknowledges an item of an ad's
  review for you, and never posts. Each post text is listed as **Unseen**,
  and the Publish stage and the upload review say how many things you
  have not looked at, with a way to the list. Highlights can run ahead
  to Publish too.
- **Run ahead can post the video** (#510): with Publish as the last stage,
  tick the YouTube, Instagram and TikTok accounts Bardo may post to and
  choose the visibility, the time, the cover and the rest there. A second
  statement says what goes out on which account, and nothing is posted
  until you accept it. After the export every upload starts at once; an
  account that something blocks is left out and named, and a failed
  upload is never sent again by itself. TikTok gets a draft to finish in
  its app. X stays with you, since it asks apps to show you each post
  first. The posts are listed as **Unseen** with their links.
- **Approve an idea and run ahead** (#511): **Approve and run ahead…**,
  beside **Approve** on Ideas, starts the idea's video and opens it with
  the run ahead form. Nothing runs until you press **Start**; closing
  the form keeps the video.
- **Run ahead can use found media** (#512): **Use found media**, under the
  research on the form, searches the media banks after the research, has
  the AI media review read what it found, and approves up to 30 pictures
  and clips for the scene plan. Only those the review warned of nothing,
  with a fit of 70 or more and a license Bardo offers. Each one is
  **Unseen** in the list until you look, and the credits go with every
  post as always. It is off until you tick it.
- **Run ahead makes the music and the thumbnail** (#865): a video that
  ran ahead used to end with no music and no thumbnail. The form now has
  **Compose the music**, when the video has none, and **Make the
  thumbnail**, for a long video with none saved. Both are on until you
  turn them off, and both prices are in the estimate and count toward
  the cap. The track goes under the voice before the render, and the
  thumbnail with YouTube's export. Bardo never replaces yours, pays for
  each once, and goes on without one that failed when you press
  **Continue**. Both are listed as **Unseen**. When a key is missing the
  form says so before you start.
- **Faster project export and import** (#702): writing a project's
  package, and reading one in, no longer flushes the disk a few hundred
  times along the way, so both finish sooner, most of all on a slow or
  network drive. The package is still checked whole before it is
  written.
- **One attention line in place of a stack of notices** (#899): what a
  video has to say (a job that failed, a budget, scenes out of date or in
  another style, clips to look at, what a run ahead left unseen) is one
  line under its stages, in the color of the most serious, with how many
  there are and the first two by name. **See all** opens every full text
  with its buttons. The scenes stay in sight however many notices there
  are. The AI check of a stage became the **AI** button of its bar, with
  the count of open notes, and **Who appears** a fact beside the video's
  title that opens in its settings. The month's budgets left World,
  Styles, Narrators, Products and Ideas: they stay in the navigation, in
  Costs, in a video's line and in the question before a job that passes
  them.
- **A video's whole title** (#900): the channel left its place before
  the title and is now the first fact after it, so a title of 30 letters
  is whole in the default window in every style. The menu beside the
  title goes to another channel's videos, and the settings of the video
  name its channel. What the video costs now leaves the header after its
  mode, its length and its look, so a wide window always shows it. In Palco the
  toolbar has a line of its own, under the notices: the stages keep their
  names, and the gallery's pictures fill the row beside the inspector.
- **What you do to a project is on its row** (#880): the project switcher
  ended in nine buttons of one weight. The open project's folder, keys,
  export, archive and delete are in the **⋯** menu of its row, and under
  the list stand **New project…**, **Open or import…** and, while you
  have any, **Archived projects**.
- **A learned style's new text is read once** (#880): text that Bardo
  proposes for a field showed three times. It is now one text in the
  field's place, with what goes struck out and what comes underlined,
  and **Edit** opens it to change.
- **Run ahead says why it cannot start before you press it** (#880): the
  button is off with the reason in its tooltip and in a line under the
  stages, with **Unarchive** or **Locate…** where that solves it. It used
  to open a dialog with one sentence.
- **Overview says a next step once** (#880): *Dossier: 2 waiting* no
  longer stands beside *review the dossier's waiting entries*.
- **A price sits with its button** (#875): every button that starts
  something paid says what it costs after its name (**Generate script ·
  about $0.21**), in Script, Music, Ideas, Narration, Scenes, Clips,
  World, Styles, the dossier, the AI checks and the editor. The most it
  can cost and who checks stand beside it. **Plan scenes** has its price
  even when it is not the next step, and a narrow bar no longer drops the
  price of **Animate**: the names of the smaller actions leave first.
  *Estimated cost* is now only in the review before a large step.
- **A narrow window opens on the list** (#876): under 960 px, Ideas,
  Research, Scenes and Clips no longer start with the side panel over half
  of the list. A button in the bar opens it (**Suggest ideas…**,
  **Research…**, **Scene details**), and so does picking a scene; each
  place stays as you left it while Bardo is open. A tour's step and a
  *show me* open the panel only for what is in it, so what they frame is
  never behind it, and their card moves off it where the window is small.
- **Every tour step lights something** (#927): the steps about Ideas and
  Accounts, which are tabs now, light the sidebar's entry that holds them.
- **Ctrl+K finds an idea that waits for you by its title** (#1019): Search
  or go to lists the ideas you have not approved or discarded yet, and
  picking one opens Ideas on its card. Before, the title found nothing and
  Enter opened help.
- **A version in another language keeps the original's pictures and sound**
  (#1038): they were copied to a folder the new video does not use, so its
  scenes, clips and music read as gone. Versions already made show them
  again.
- **The check of a long narration no longer goes back to 0%** (#1038): its
  progress started over each time the sound of the next part was prepared.
- **The list of voices loads after a key is saved** (#1038): with the list
  open while an ElevenLabs or Gemini key was added or removed, it waited
  for ever.
- **A list inside a page scrolls by itself** (#1038): the wheel moved the
  list and the page together. Now the page waits for the end of the list.
- **Channels of one project stay together when settings are brought in**
  (#1038): with an archived project of the same name in the way, each
  channel of the file got a new project of its own.
- **A narrator whose voice is gone says so in full** (#1038): in a narrow
  window the notice beside the voice was cut.
- **A limit at a provider says what to do** (#1038): wait and retry. It
  spoke only of YouTube's daily quota, whoever the provider was.
- **The list of posts that did not go out fits a narrow window** (#1038):
  its title, or **Decide later**, ran past the card where the letters are
  wide.
- **The preview of a composed scene follows its clip** (#1038): made again
  for a pose kept or graphics changed elsewhere, the clip was new and the
  preview beside it still the old drawing.
- **A picture World refuses says its size** (#1038): the message had a gap
  where the width and height go, as they show on Products.
- **A narrow editor says whole that it is making light copies** (#1038): in
  a 640-pixel window the lines over the preview were cut above and below.
- **Small amounts read "under $0.01"** (#1038), no longer "up to under
  $0.01".
- **A video outside a channel follows *Default*, not a channel** (#1053): its
  settings said *Channel default* and *Channel's* beside the narrator, the
  format, the style and the mode it would use. They now say *Default*.
- **Composing many scenes shows how far it is** (#1053): the job counted each
  clip only as it came to it, so ninety scenes read 92% with eight made.
- **The word *Version* over a model stays whole** (#1053): in a theme with a
  monospaced font it broke in two over a short version.
- **Keep editing goes to what a refused save left wrong** (#1053): in a
  template or an account whose *Save* was refused, *Keep editing* gave the
  keyboard back with the field out of sight. The field comes into view.
- **Unseen counts the open notes of a research** (#1053): after a run ahead
  the list counted what the checks of the script, the scenes and the rest left
  open, and nothing of the check of the dossier's entries.
- **Costs says when money was spent for no channel** (#1059): a learned
  style, a product or a narrator's look read as an unknown channel. The
  count of notes under a scene is also whole in a narrow window.
- **The Overview and Videos open at once with a large library** (#1039):
  the next step of each video read every cost of the month again to say
  what it would spend, so hundreds of videos and thousands of costs held
  the window. The month is now added up once, and again only after
  something is saved.
- **Sharing an item says it worked where you look** (#1039): after
  **Make global**, "It's in the global library now" was written at the end
  of the page, out of sight. It now stands under the item's name.
- **A delete or archive question opens up by itself** (#1039): asked while
  a job of the project ran, it stayed blocked after the job had ended,
  until you closed it and asked again.
- **A project folder that is gone is not made again in silence** (#1039):
  with the folder moved or its drive unplugged, a video's job could make a
  new one in the old place and save there. It now waits for the folder; a
  picture or a voice already paid for is kept, and put in the folder when
  it is back.
- **Import and Cancel stay in view for a package with much in it**
  (#538): a long list pushed both out of the window. The list now rolls
  above them, and the keyboard goes back to the projects when it closes.
- **The form of a linked copy takes no text** (#1078): the fields of a
  narrator, a product, a place, a character, an object, a style or a
  template that follows another project's took words that could never be
  saved. They are read-only now, and their text can still be selected and
  copied. **Unlink** makes the copy yours to change.
- **An item from a file gets a name of its own** (#1078): a narrator, a
  product or a style opened from a file took the name of a global one that
  the project already listed, and the two read the same. It now gets
  **(imported)** after its name.
- **What an action said goes with the next one** (#1078): "Saved" or
  "imported" stayed on the screen after something else was done there, and
  read as if it were about that. So it is in Narrators, Products, World,
  Styles and Templates.
- **Tab stays in the project switcher** (#1078): with the switcher open,
  Shift+Tab in its search took the keyboard to the page behind it. Tab and
  Shift+Tab now go round inside it until it closes.

### Jobs

- **The run ahead form knows what you changed while it was open** (#1039):
  it sends you to Settings to switch a media bank on, save a key or
  connect an account, and on your return it still said that it was
  missing. Now the choice can be ticked at once, and what you had already
  chosen stays. If the last stage you chose was done meanwhile, or the
  channel or the visibility of a post changed, it asks you to accept
  again.
- **A job that waits for its project's folder says so even after a failed
  attempt** (#1039): it said that it was trying again by itself, which it
  does only once the folder is back or the project leaves the archive.
- **OpenAI's model shows by its name** (#1039): when OpenAI answered with
  the day of its version, the code of the model was shown in its place.
- **The window no longer freezes while a large file is written** (#1082):
  during the export of a project with gigabytes of media, anything Bardo
  saved, a click on **Cancel** included, could wait for half a minute with
  the window stopped. Packages, backups, moved folders, exports and copied
  videos now go to the disk a little at a time, and a save waits only
  moments.
- **A job's progress bar says which job it is** (#1039): a screen reader
  read a percentage with no name.
- **A job that failed for good no longer says it is retrying** (#798): when
  a provider could not be reached and Bardo's automatic attempts were
  over, Jobs, the stages and the scenes still said "Retrying
  automatically". They now say to try again in a while, and only a job
  that is really waiting for its next attempt says that Bardo retries it.
  In a narrow window, the reason under a stopped stage wraps instead of
  running past the edge.
- **A control video is not built twice** (#912): changing a take's
  mode or set and changing it back while its control video was being
  built started the same build again beside the first. The second now
  waits for the first and uses it.
- **Saving waits for the background agent** (#899): saving something while
  the agent was writing could fail at once with "database is locked". It
  now waits its turn.
- **A job that ended says when, and what it cost** (#880): each row under
  **Failed** and **Finished** has its end and, where it paid a provider,
  its price. The test jobs left the top of the panel for **Settings ›
  About**.
- **A missing model is no longer blamed on ffmpeg** (#1019): when the model
  that reads the depth of the stills, or the face in a narrator's look, is
  missing or does not run, the job now says so and what to do.
- **Forgetting a deleted project's name reaches the open Jobs panel**
  (#1039): the name left Costs but stayed in the panel's rows until
  something else changed. It now leaves both at once. In Costs, the
  row of a deleted project wraps, so its name is no longer cut by its date.
- **A failed job no longer names the wrong provider** (#1039): with OpenAI or
  Gemini writing, the details of a failure often said "Claude".
- **A cancelled job no longer shows a cost that was given back** (#1039,
  #1073): when the provider cancelled a clip or a bridge before starting it,
  Costs took it out but the row in Jobs kept the amount.
- **A refusal for lack of permission says so** (#538): when a key or a
  plan is valid but may not do what was asked, the job says so for a plan
  too, and where in Settings to check it.
- **Jobs closes from its own panel** (#536): in a narrow window the panel
  lies over the button that opened it, so it has an **×** of its own.
- **A model put back in place is found by Retry** (#536): the depth of stills
  failed again until Bardo was opened again.
- **A cancelled script check stops saying that it is reading** (#1078): its
  card said **Reading the script…** for a moment after the job was
  cancelled in Jobs. A video's page now follows at once.

### Settings

- **What a provider says of a refused key shows whole** (#539): under
  **Test key**, a long answer ran past the window's edge. It now wraps in
  the key's row, in **Keys and plans** and in **This project**.
- **ElevenLabs' key steps name what recording yourself needs** (#226):
  the card and the guide listed only the permissions of narration and
  music, so a key made by following them was refused at a capture's
  transcription and voice. They now name Speech to Text, Speech to
  Speech and Audio Isolation too.
- **Settings is a list you can search** (#906): its places stand at the
  side in five groups (General, AI, Production, Publishing and This
  project), and a search over their options opens the place at the one you
  pick. In a narrow window the list is the page, and a place opens over it
  with a way back; the keyboard alone does all of it.
- **Keys and plans in rows** (#906): each provider says what it is for and
  whether its key is saved, with one button that opens its field in the
  row. The place was called **API keys**.
- **A project's keys in the same rows** (#973): **This project** showed
  every provider's field at once. It now lists them as **Keys and plans**
  does, each saying whether the project uses the app's key or its own; the
  row opens on the field, the test and the key's budget. A key that cannot
  be read says so under its row, with what to do.
- **Who does the work and Language and help are places of their own**
  (#906): which provider or model does each part of the AI work, and
  which of a key and a plan pays, left the keys' page; the interface
  language, Ask Bardo's model and the tours left **Appearance**. Links to
  the old places still land.
- **Settings has a place for Checks** (#878): the reuse notice, the limits
  of excerpts, the variety notice and the pacing check left **Dossier** for
  a place, a guide page and a tour of their own. Their numbers are typed, as
  the others in Settings are, in place of **−** and **+**; links to the
  old place still land on them.
- **The licenses of found media are a table** (#878): each row says
  whether the license is offered and whether credit is required, and
  opens to show its terms.
- **Each setting explains itself once** (#878): one line under a setting
  says what your choice does, its name's tooltip says what the setting is,
  and **More in the guide** stands once beside each group's name. The
  themes stand five to a row, or three and two in less room.
- **The last place of Settings can be reached in a narrow window** (#1039):
  under 960 px the list of places ran past the bottom of the window by
  the height of the header, so **This project** was cut or out of reach.
  The list now ends with the window, in every interface style.
- **Check waits for a program that is there** (#538): with a program file
  you chose and later moved, a plan's **Check** ran and failed. It is now
  off until the file is found or another is chosen.
- **Who does the work says which key is missing** (#538): a provider that
  cannot be picked yet names, on hover, the key it needs.
- **A failed job's long buttons wrap** (#538): **Try again after the
  reset**, with its date, ran past the edge of the Jobs panel. It now takes
  the lines it needs.
- **BytePlus ModelArk's steps are numbered right** (#538): a line that went
  on with step 5 showed as another step 5.
- **The privacy policy names X and GitHub** (#538): X was missing among
  the networks that get what you post, and GitHub as where Bardo looks
  for its new versions. What is sent did not change.

### Models

- **Every provider on its current models** (#729): Claude writes with
  **Opus 5.6**, at the same price; JEV ranks with **1.16**; ElevenLabs
  composes with **Music v2.5** (version 1 leaves on January 31), checks a
  capture with **Scribe v3** and changes its voice with **Voice Changer
  v2**; Google reads a style's reference videos with **Gemini Helium**,
  composes with **Lyria 4** (US$ 0.10 a track, for narrations of up to
  4:45 in place of three minutes) and draws with **Nano Banana 3** by
  default, at about half of Nano Banana 2's price. Google has
  deprecated Nano Banana 2 and names Nano Banana 3 in its place: a choice
  of it now draws with Nano Banana 3. **Gemini Helium** is also a new main
  model for text, at half of Gemini 4 Neon's price. The built-in prices
  follow the providers' pages of 2026-12-22; prices you changed, and costs
  already recorded, stay as they are.
- **The Claude plan needs Claude Code 2.1.354** (#729): the first version
  that knows Opus 5.6. On an older one the check says to run
  `claude update`.
- **Narrate with Eleven v4** (#732): **ElevenLabs narration**, in Settings ›
  Who does the work, picks the model your ElevenLabs voices read with. **Eleven v4**
  is more expressive, at the same price; it has no **Style exaggeration** or
  **Speed**, so both are off in the narrator form. **Multilingual v2** stays the
  default. Words in square brackets are read, never acted out, and the
  captions show the script as you wrote it.
- **Seedance 2.6 and 2.6 Flash for scene clips** (#730): both at 720p and
  1080p, for clips of 4 to 30 seconds, straight from BytePlus ModelArk
  and on the Higgsfield plan. They take the scene's references, and on
  the plan its motion guide too. **2.6 Flash** makes 1080p for about a
  third of what Seedance 2.5 costs on ModelArk, and 720p for two thirds
  of 2.5 Flash. Neither makes drafts: Seedance 2.5 stays for those, and
  every model you already chose stays as it is. Higgsfield's API does
  not offer them yet.
- **Kling 4.0 and 4.0 Flash for scene clips** (#731): 4.0 at 720p and
  1080p, for clips of 3 to 30 seconds, and 4.0 Flash at 720p, for 3 to 20,
  with a Kling key, on the Higgsfield API and on the Higgsfield plan. Both
  take the scene's references, up to ten pictures with the scene's image
  among them, and 4.0 can end a clip on a given frame, so it also makes
  bridges between cuts. They always make sound, at no extra cost, and the
  cut and the render leave it out. The Kling key you saved works as it is, and every model
  you already chose stays.
- **Claude plan through `claude.cmd`** (#1049): a scene plan, or any
  other job that needs a structured answer, failed saying the key was
  rejected. It now says to choose `claude.exe`, and offers to run on
  your API key. With **When the plan's limit is reached, use the API
  key** on, it goes to the key by itself, after the usual budget check.

### Appearance

- **Every theme in the Appearance panel can be clicked** (#1096): under
  Brass and the Phosphor themes the list ends below the panel, and a click
  on its last theme closed both without choosing it.
- **A notice that lacks something has the button that goes there** (#965):
  where a screen used to say "save a key under Settings", it now says what
  is missing and has **Open Keys and plans**, which opens that provider's
  row, ready for the key. An account to connect has **Open Accounts**, the
  privacy policy **Open About**, a step another provider can do **Open Who
  does the work**, and a narrator or channel to finish **Open Narrators**
  or **Open Channels**, on the one of the video. With the key saved, the
  notice is gone when you come back. On Ideas, approving an idea with the
  keyboard leaves the focus on **Open video**.
- **An open menu is never covered, and one question fits every paid step**
  (#748): the ⋯ button's tooltip was drawn over the first row of its own
  menu; it now stays away while the menu is open, and so do the ones of
  the video switcher, of the menus of tabs and views and of where a
  scene's chat shows. Past a budget or
  a video's cap, or without a known price, Bardo asks **Continue anyway?**
  in place of *Generate anyway?*, since what waits may be a reading, a
  check or a post.
- **Long tooltips stay in the window, menus of choices look alike, and
  the mode shows in full** (#779): a long tooltip, such as the one of
  the **+N** in a video's header, now wraps instead of running off a
  narrow window. The menus that name a model look like the other
  selects beside them, and show each price whole. In a video's settings,
  **Mode** has a line of its own and is no longer cut; what the whole
  video costs in it, and a missing key, are said right under it. A button
  that is pressed, switched on or has its menu open stays readable in the
  high contrast themes.
- **Amounts in Portuguese stay whole, and their fields take a comma**
  (#782): with the interface in Portuguese, a line no longer ends between
  "US$" and its number, and a field that holds an amount (a video's cap,
  the cap of its performed takes, budgets, rates) shows 5,00 instead of
  5.00. In both languages a comma and a point are read as the same
  amount. One that could be thousands or decimals, such as 1.000 or
  1,000, used to be read as one dollar; it is now refused, with how to
  type it.
- **Long titles wrap on every screen** (#845): in a narrow window, a title
  that holds a long name, such as the one over **Delete…** for a video,
  ran past the edge and was cut, and so did the label over a field. They
  now take as many lines as they need, and what stands beside a title
  stays in sight.
- **Long section names wrap on the Guide** (#843): in a narrow window, a
  long section title ran past the edge and was cut, and so did the
  buttons to the guide's sections under an answer of Ask Bardo. Both now
  take as many lines as they need.
- **A tour's card always shows its buttons** (#840): a long step could
  make the card taller than the window and leave **Next** and **Back**
  below its edge. The step's text now scrolls inside the card, with a bar
  beside it, by the wheel or by ↑ and ↓, and the buttons stay in sight.
  The list of keyboard shortcuts scrolls the same way.
- **Products no longer cuts texts in a narrow window** (#847): on the
  Sheet, where a claim comes from and its buttons, and on Ad angles, an
  angle's marks and an audience with a long name, ran past their card.
  They now go to the next line, and the notes on an angle not ranked yet
  or on a claim the sheet lost show whole.
- **Nothing runs past the edge in a narrow window** (#849): long buttons
  (such as the ones that accept the privacy policy, allow a style or
  export a prompt template), prices in a menu, a row of Costs and notes on
  Styles, Clips, Render, Performance and **Settings › Appearance** were
  cut. A long button now takes a second line, and the rest wraps. A theme
  with no rank yet says what to do in full.
  On Costs and Performance, the words beside a number now stand on the
  same line as it, not a little below.
- **Every text takes a size of the interface style** (#866): the names in
  every side list, the titles of the AI checks and of many cards, and the
  values in **Settings › Dossier** were drawn at one size in every style.
  In Bancada a list's names were larger than the title of what they open,
  and in Palco a check's title was smaller than what it holds. A list of
  names alone, such as the kinds of **Templates**, is also tighter,
  so more of it fits on screen.
- **A page's title, tabs, text and cards start at one left edge** (#867):
  what a page holds stood 8 px to the right of its title, and a quiet
  button under a paragraph, such as **Continue**, a few more. Text typed
  in a field of several lines now starts where it does in a field of one
  line, and its example text wraps instead of being cut at the edge. On
  **Narrators** the sliders of a voice all end at the same place. Fields
  and buttons no longer touch inside a sunken box, such as **Export to
  another project** in World.
- **A press at a field's edge types in it** (#867): it lit the field, but
  no key reached the text.
- **Tour this list fits its card** (#867): in the list of scheduled posts
  that did not go out, the button goes under the title where the two do
  not fit on one line.
- **What is chosen looks chosen, the same way everywhere** (#868): picking
  one of a few had four looks, and in one of them the choice in force
  looked like a disabled button. It now stands raised in one control on
  every screen, and in high contrast with a check. Long lists, such as an
  ad angle's framework or the dossier's kinds, open in a menu. A filter
  that is on, such as the dossier's **Waiting only**, is a chip with a
  check, and **Show the offer** on an ad's end card is a checkbox.
- **An open list has text the size of its field** (#868): the
  options of a select were larger than its field in Bancada and smaller
  in Caderno.
- **Text position keeps its words whole in a narrow window** (#915):
  on Publish, the six places a thumbnail's text can sit broke inside a
  word in Portuguese (*esquer / da*) in Palco and Caderno. Their columns
  now leave more room to the names, and in high contrast the chosen one
  has an outline instead of a check.
- **Costs' budgets add up** (#873): a provider's row now shows what the
  app's key spent, the same amount its bar and percentage measure, where
  it showed what projects' own keys paid too (*$14.45 of $10.00 · 79%*).
  What those keys paid is said under the row and stands against each
  project's budget in its own table, whatever the filter. Budgets in
  alert, here and in the navigation, count the projects' budgets too.
  Providers with no spending and no budget fold behind one line, and in
  Palco the cards under the table stand side by side.
- **Costs is shorter to read** (#974): a month with nothing spent keeps its
  providers behind one line, a click from **Set budget**; a long title
  under **Most expensive videos** takes a second line before it is cut; and
  the header no longer starts with an *Overview* that led nowhere.
- **Overview says which budget is closest to its limit** (#873), under
  the month's spending, with **Open Costs** beside it.
- **Words and numbers stay whole in a narrow window** (#880): a figure's
  card takes a row of its own rather than break its label inside a word,
  the month's total never breaks inside the number, a budget's two
  buttons stay side by side, the address X asks for stands on a line of
  its own, and the field to ask Bardo again shows its whole hint.
- **Every sample stays in its frame** (#880): Palco's drawing no longer
  covers its name in the **Appearance** panel, and the samples of themes
  and styles follow the round corners of their cards.
- **Tab never leaves you looking at the wrong part of the screen** (#886):
  when **Tab** or **Shift+Tab** goes to a control out of sight, what
  scrolls around it moves just enough to show it whole, with its ring, on
  every screen, in the panels and in the editor. A click never scrolls the
  screen, and where you scroll to stays until the next **Tab**.
- **Channels opens on the channel you used last** (#871), not on an empty
  form. A new channel asks first for its name, niche, language, country
  and narrator; the other groups are closed under them, each with its
  values in one line, and open by their name.
- **Save works the same in every form** (#871): in Channels, World,
  Narrators, Products and Styles it comes on when there is something to
  save. While it is off, the line beside it says why: nothing changed, or
  which required field is empty. A saved item whose required field was
  emptied can no longer be sent to save. While the form of a new item is
  open, or holds edits not saved, the **New** button at the top gives up
  the accent color. With no project open, a new channel says so from the
  start.
- The line under a product's **Kind** is about the kind picked; it spoke
  of ideas whatever the kind (#871).
- **A wide window is used** (#901): from 1600 px wide, Videos, the
  Overview, World's list, the highlights of a video and Costs fill the
  window with cards and tables, in place of leaving its right half empty.
  A character, a product, a channel, a narrator and most places of
  Settings put their fields in two columns. A script and the guide keep
  the width they read best at, in the middle. A smaller window stays as
  it was.
- **Videos starts a video and keeps the published ones apart** (#901):
  **New video** opens Ideas, a choice over the list shows one channel's
  videos when there are more, and what is published has a list of its
  own, with the picture, the day it went up and its views.
- **Typing keeps up in every form** (#944): in Channels, World and
  **Settings › Appearance** the letters and shortcuts waited in line
  behind a screen that was slow to lay out. Nothing looks different.
- **Three details of a new channel's form** (#944): a closed group opens
  by the line of values under its name too; a graphics color that is not
  valid scrolls into view with the line that says so; and the tour lights
  the themes and the look when it speaks of them.
- **What you type right after New goes in the name** (#947): *New
  character*, *New place*, *New object*, *New narrator* and *New product*
  put the keyboard there, as *New channel* does. The video settings dialog
  is laid out with less work, and World's list of looks says that it is
  empty in the interface's language.
- **An empty screen says what goes there and has the button for it**
  (#869): in a project with no channel, Overview, Research, Ideas,
  Videos and Performance were one gray sentence. They now have an icon,
  what goes there, why it is empty and **Create a channel**, which opens
  the form ready for the name. Ideas with no idea has **Suggest
  ideas** with its price, Videos with no video has **Open Ideas**, and
  the lists of the library, Jobs, Costs and a video's stages say it the
  same way. Overview no longer says there is no project while one is
  open. A picture not made yet has a picture's icon in its place. The
  welcome tour is offered in a corner, and the offer leaves when you
  open another screen.
- **A new Bardo shows the way to the first video** (#902): until there is
  one, Overview has three steps, **Create the first channel**, **Connect
  the AI that does the work** and **Choose the first idea**. Each says
  where it stands and has one button, the next one in the accent color,
  and one done on another screen counts. The step of the AI says which
  key is still missing, and that voice and pictures can wait. Under them
  are the 2-minute tour, bringing settings from another copy of Bardo,
  and **Skip**. The steps go away with the first video, and the Overview
  page of the guide brings back the ones skipped. Someone who has a
  video never sees them.
- In a narrow window, a click on the open **Jobs** panel no longer presses
  the button of the screen beneath it (#869).
- In Caderno's navigation menu, in a narrow window, **Tab** and the arrow
  keys go through the places, and **Enter** opens one. The button that
  closes the menu shows its icon, which was missing (#934).
- **Tab stays with what you can see** (#931): it no longer stops on what
  an open side panel, the jobs or the Ask Bardo panel covers, **Plan
  again** and its price included; it stays inside an open dialog until the
  dialog closes, and then goes back to the button that opened it; and in a
  source video's **Details**, on Highlights, it goes on from **Link** to
  **Channel** and through to **Save**. The ring is closed all round where
  an edge used to cut it: in the title bar, in the notices, in **Unseen**
  and beside the names of a transcript's speakers.
- **The navigation and a video's stages work with the keyboard** (#937):
  **Tab** stops once on the navigation, at the place you are in, and once
  on the stages, at the open one. The arrows, **Home** and **End** move
  inside, past the stages that are locked, and **Enter** or **Space**
  opens the one with the ring. Where only an icon fits, the ring brings its
  name. It works in every interface style, and the keys are in **Keyboard
  shortcuts**. The ring also stays when the mouse only moves, and the name of Caderno's menu button no longer comes back
  over the screen after a click on it.
- **Every list opens its items with the keyboard** (#988): **Tab** went
  past the lists of channels, accounts, World, narrators, products, styles,
  templates, sources and posts, and the networks of Render and Publish, so
  only the mouse could pick an item. Each list is now one stop, on the open
  item: **↑** and **↓** open the one before or after, **Home** and **End**
  the first or the last, and the list scrolls to keep it in sight. Home and
  End also work in Settings, the Guide and a video's scenes. With words not
  saved in the open item, Bardo now asks before another takes its place, by
  key or by click: **Save and open**, **Open without saving** or **Keep
  editing**. They used to go without a word.
- **More places ask before words not saved are replaced** (#879): the
  button for a new item, World's tabs (characters, places, objects), a
  template's older versions, another channel or account on Accounts and an
  item opened from another screen used to drop what was typed. Each now
  asks first, as the lists do. **Save anyway**, for a narrator or product in
  use, then opens what you had asked for. Going to another place and back
  keeps what was typed in a template, as it does everywhere else.
- **Another project asks before words not saved go** (#1004): opening another
  project, from the switcher, with **Ctrl+K**, by a new project, a folder or
  an ad's video, or archiving the open one, dropped what was typed on any
  screen without a word. Bardo now asks once, names every screen with words
  not saved, and offers **Save and open**, **Open without saving** or **Keep
  editing**. A screen that cannot be saved comes to the front and says why.
- **Ideas, loose videos and project keys are asked about too** (#1007):
  opening another project dropped an idea being written or edited on
  **Ideas**, a **New loose video** half typed and a key or a budget typed
  for the project. The same question now names them, and never shows a key.
  On **Ideas** it also comes before another channel, and before another
  niche or idea takes the place of the one being edited. Niches typed on
  **Research** stay with their channel until you research them, and a new
  loose video is still there after you open another one. A key or a budget
  is always saved for the project on screen: a budget typed after changing
  projects could go to another one, or nowhere.
- **What you type on the Dossier is kept** (#1011): an instruction for the
  research, a wish for the story bible, a question, an entry, a media term,
  a candidate's look and the form of a declared import were lost when
  another video or project opened, and some when another entry or term did.
  Each now stays with its video, also after Bardo closes, and a notice goes
  back to the ones not in sight. So do a request typed in a scene's chat and
  not sent, and what is particular to someone who appears in the video. A
  file being imported goes on when you open another video. In Costs and in a
  project's keys, a budget or a rate being typed is no longer replaced by
  another row's: each row has its own field, and the question before another
  project opens saves them all.
- **Keep editing goes to the field to fix** (#1012): when what you typed
  cannot be saved yet, **Keep editing** now puts the keyboard in the first
  field that needs fixing and brings it into view, on every screen that asks
  about words not saved, and so does a save that is refused. When it can be
  saved, the keyboard goes back to where it was. **Save anyway** opens with
  the keyboard on it, the question names the project that opens, **Change
  the basis** of a declared file puts the keyboard in its form, and a
  template with words not saved comes back where you left it, not at the
  start of its texts. After a save made by keyboard, Tab goes on from
  **Save**, not from the top of the window.
- **An item opens at its top** (#1004): it used to open as far down as the one
  before it, with its name out of sight. A click beside the question about
  words not saved no longer takes the keyboard off its answers, and
  unarchiving a project no longer changes the open one.
- **An item open in two places shows the same in both** (#1008): a narrator
  renamed on the project's **Narrators** kept its old name in the **Global
  library**, and a save there brought the old name back. The same went for
  its other details, its look, and for products, characters, places,
  objects, styles and templates. What you did not touch now follows what was
  saved in the other place, and what you typed stays yours to save.
- **Archive and Delete keep the keyboard** (#1010): opened from the **⋯**
  menu of a project or of a video, or from the bin of an archived project,
  their dialog left the keyboard behind it, on the list. It now has the
  keyboard, a delete in the field for the name, and **Tab** stays inside.
  **Esc** and **Cancel** go back to the button that opened it. On a scrolled
  page a video's dialog now comes into view from its title on, and
  **Archived projects** opens with the keyboard in its list.
- **The project switcher by keyboard** (#1004): Enter and Space closed the
  list instead of pressing the button or typing the space, so a new project's
  name took no space and Enter did not create it.
- **More of the lists by keyboard** (#879): the question about words not
  saved opens with the keyboard on an answer; **←** and **→** move through
  items shown as cards; **Space** on the networks of Render and Publish ticks
  the open one; the tabs under a header, such as **Channels** and
  **Accounts**, are a stop for **Tab**. The open item is always brought into
  sight, also after **Ctrl+K** and when the window gets smaller, and the
  accounts say which channel they belong to.
- **Search or go to finds a place by its name in the navigation** (#870):
  typing *Ideas* or *Channels and accounts* found no place, and **Enter**
  opened Ask Bardo. Each is now a row with the navigation's icon, followed
  by its tabs (*Ideas › Research*), and **Guide** is there too. Before you
  type, the open video and its next step come first. The first row, the
  one **Enter** runs, is the best answer: never an action that costs money
  or Ask Bardo while something else answers.
- **Ctrl+K** over the open project switcher or Appearance panel closes it,
  instead of leaving it behind the list (#870).
- **The keyboard no longer loses its place in the help menu** (#1049): on
  a stage that explains much, going down the sentences could leave the
  chosen *More in the guide* just under the edge, and Tab did not move
  the sentences at all. What is chosen now always shows.
- **A click in Search or go to always runs the row clicked** (#533): a
  click that came right after the last letter typed could run the first
  row of the list instead.
- **Every option of an open list has a name** (#533): a screen reader now
  says each option of a list such as Theme or Channel. It read them as
  rows with nothing in them.
- **The arrows and Esc work on all of an answer** (#533): once Tab was on a
  button of an answer of Ask Bardo, ↑ ↓ and Esc did nothing. They now move
  on from it and go back to the field.
- **Settings says what Sidebar does in Caderno** (#533): collapsed, it is a
  menu there. The text promised icons in every interface style.
- **The lit row of Search or go to is easy to see** (#940): it has a bar at
  its start in the focus color, in every theme. Its ground alone was a
  shade off the list's, faintest in High contrast and Graphite. And on a
  video already at its next step, Ctrl+K then Enter no longer opens the
  archived videos: what is in the **⋯** menu comes after what the screen
  shows, and does not lead the list.
- **Seven small defects** (#940): on Ideas, *Idea added* wraps in the panel
  instead of running past its edge. The bar for the installer's settings
  file says the file's name, with its path on hover. World and Highlights
  with no project open use the whole page. With **No project** open and no
  project made, the empty places offer **Create a channel**, not a list with
  nothing to open. Narration, with nobody to read the script, has **Choose a
  narrator**. World's and Styles' titles stay whole in a narrow window: the
  choice of kind goes to a line under them. And in Settings, Gemini's key
  says that it writes text too.
- **A dossier's entries come first** (#969): the check of the entries
  against the research is now the **AI** button of the bar, with its count
  of open notes, as on Scenes and Clips, and no longer a card over the
  list. **Confirm all waiting** is the highlighted button while entries
  wait, and **Add an entry** when none does; both stay in the bar as you
  scroll. The filters share the line of the list's title, and an AI note
  on an entry is set apart by a line at its left, not by a box.
- **A narrow window keeps the title** (#970): a video's title was cut to a
  few letters beside **Run ahead…**, which kept its words while it was off.
  It is now its icon there, as when it is on, and its tooltip says its name
  and why it is off. A place of **Settings** opened over the list goes back
  by an arrow, so its name is whole. The name over a form takes a second
  line before it is cut, and the bar under it takes one line: with no room
  beside **Save**, *No changes to save.* is in the button's tooltip. A key,
  sign-in or app Bardo cannot read from Windows says so in full under its
  field, where the mark beside the name cut it.
- **An open record is headed by its name** (#971): World, Narrators,
  Products and Channels, and their tabs in the global library, said *Edit
  character* and the like over the form. They now say the record's name,
  and it changes as you type it. In World, the reference pictures come
  first and are larger, so a character opens on its portrait: over the name
  and the appearance, with **Show all** past the first line, or beside them
  in a wide window. Sharing goes to the
  end, and the name has under it how many videos use the item. A narrator with
  a look and a product with a photo show it beside their name.
- **Windows from 1200 px are used** (#985): the Overview, Videos, Costs,
  Performance and a channel's network accounts left a third of the window
  blank until it was 1600 px wide. They now fill it from 1200, with every
  text as short to read as before. In Palco the Overview's spending and
  channels stand beside the videos where they fit. In the reading view the
  scenes take the width of the page: an open scene has its pictures beside
  its details, and a wide window shows the prompt beside the narration.

- **One name for each thing** (#879): a video's idea is an **idea** on
  every screen, with **Suggest ideas** on **Ideas**; *themes* are only what
  a channel always comes back to and the colors of the interface. Who reads
  a video is its **narrator**, never a persona. **Search or go to** still
  finds a place by the name it had. In Portuguese the prompt templates are
  *Modelos de prompt*, since *modelos* are the AI models.
- **Ages you can read** (#879): *5 h ago*, then *yesterday*, then *3 days
  ago*, and after a week the date. Rest the pointer on one for the exact
  day and time.
- **Fewer figures on an idea** (#879): its card shows one confidence, and
  how sure the engine was of each reason is under **Details**. The rows of
  Videos and Overview say **Short** or **Long** without the measures.
- **Messages that speak of what you asked** (#879): a check or **Make
  version** with no key saved no longer says that the key is for writing
  scripts or metadata, a file that a media bank refused says to pick
  another, and the editor gives its reason for a clip it could not read in
  the language of the interface. The search box of a list to choose from is
  in that language too.

- **Wide windows and tours, the last details** (#879): in the reading view
  a window about 1600 px wide cut a scene's narration that a narrower one
  showed whole; the narration now keeps its width and the prompt takes the
  rest. From 1600 px, a highlight lights up as a whole card under the
  pointer, and **Settings › Networks** has its two columns start on one
  line, under a title that covers both. A tour's light, and **Show me**,
  scroll to what is below the end of any page, as the ideas on the Overview
  in Palco. The Videos tour starts on the list of videos, and one left
  halfway gives back the list or the video that was open; **Show me** on
  **New video** no longer opens a video instead. The Scenes tour's longest
  step fits without scrolling. A video's row on Ideas repeats its title
  under the pointer only when it is cut.

- **One of a thing reads in the singular** (#966): *Render 1 files now?*,
  *Generate 1 images*, *1 clips have no media* and thirty other lines now
  say one file, one image, one clip, in both languages. Lines with several
  counts, such as what a project package holds or what deleting a project
  removes, give each count after its name: *Channels: 1 · Videos: 4*. A
  month of Costs with no spending says so, instead of counting providers.
- **Eleven small defects of the second review** (#975): *Save as new
  version* on Templates is off until something changes, and *Discard
  changes* shows only then. The editor counts the light copies it makes
  once, no longer calls them proxies, and its ruler's first label clears
  the playhead. A failed job no longer shows a full bar, says which of
  the dossier's two jobs it was, and leads with its video. The guide's
  index and a new channel's closed groups take more lines before they are
  cut, the Overview says every video's stage, and the navigation says
  where a low window hides places. A highlight has one button that opens
  the editor, Research says which videos it measured once, and a Short's
  YouTube post says in one line that it has no chapters or thumbnail.
- **The highlighted button is the next step, and it is in view** (#968):
  on an ad's Brief, **Confirm the brief** stays at the foot of the page
  with what is missing beside it, and **Go to the script** takes its place
  afterwards. Once everything chosen is rendered, Render leads with **Go
  to Publish**. Clips opens on the first clip to review, as Scenes does,
  and goes on to the next once you decide. A source video with moments
  suggested opens on its **Highlights** tab, with **Keep** highlighted. On
  Research, with every niche measured, **Suggest ideas** on the best one
  leads instead of running it again. A tab or a scene you picked stays.
- **The next step shows in a narrow window, and the keyboard starts where
  a button led** (#879): on Clips and Scenes, with the panel closed, the
  button that opens it is highlighted and says **Review scene N** while
  that scene has something to decide. **Open Accounts** and **Open About**,
  beside a refusal, put the keyboard at what they opened. Selecting a whole
  script with Ctrl+A no longer moves the notes beside it, a question about
  a price that is a ceiling says "at most" as its button does, and the
  synthetic-content line of an upload's review wraps instead of being cut.

- **What waits for you comes first, and its button is in view**
  (#1020): with texts written by Bardo waiting, **Styles** led with *New
  learned style*; now it opens on the oldest text, with **Accept** as the
  main button. A character of **World** with a pose to review says so
  under its name, with the way to it. **Ideas**, in the navigation, opens
  on the ideas while any waits. In a small window, **Open in the editor**
  of a highlight stays at the foot of the page, the player leaves no
  blank half beside it, and **Capture** and the sources of **Highlights**
  open with their next button in view. An open source shows its whole
  name over its tabs, and its player fits beside the jobs panel.
- **A project whose folder is gone keeps its list in the window** (#1020):
  the notice about the folder went under the list of projects and, with a
  long path, pushed *New project* below the window. It now comes first, in
  the list's own space.
- **Ten small defects of the screens, and what was left of the last
  rounds** (#1021): a global narrator or product says *Global* once;
  **Ideas** puts two cards side by side in a large window, and with ideas
  waiting the first one's **Approve** is the main button. The marks that
  were cut in Costs, the Dossier and Settings › About are whole.
  **Render** sets *On* and the loudness at the size of its other figures,
  the claims of a brief and the notes of a narration's check are no longer
  a box in a box, and a template's variable never breaks inside its
  braces. In Caderno, in a narrow window, a next step that costs money
  shows the same arrow as the free ones, with its amount.
- **The keyboard goes on from where it was** (#1021): the search field and
  the jobs line of the title bar take a Tab stop; **Unlink** on Publish
  leads to the field for the next link; in Styles and in a character's
  poses, deciding on one item brings the next one into view, the text or
  the picture with its button, and after the last one Tab goes on from
  there. The button of a pose that waits says **Review** and its name, and the
  editor's tour names the keys of the timeline.

- **Every control says its name to a screen reader** (#529): the
  navigation, a video's stages, the rows and cards of every list, the
  editor's buttons and the clips, captions and sounds of its timeline were
  missing for Narrator, or were read as "button". Each now says what it is
  and what it is called: a field by its label and not by its example, an
  info mark by what it is about, a choice by whether it is the chosen one,
  and the *Edit* of a card together with the card's name. The window's
  minimize, maximize and close have names too. Nothing looks different.
- **A click on Videos opens the video under the pointer** (#1058): the
  rows grew as each video's stages were read, one at a time, and pushed
  down the ones below, so a click in that moment could open the video
  above. A row now has its height from the start, in the three interface
  styles and in any window. For that, a step's price stays beside its
  button, and clips that are drafts first show two short amounts (~$1.40 +
  ~$3.00), with the words in the button's tooltip. The list of
  **Highlights** moved in the same way as its first picture arrived or a
  file turned out to be gone, and no longer does: a video's state has a
  line of its own there.
- **What opens from the title bar closes a tour** (#536): the menus of the
  title bar opened under the tour's card.
- **One click is enough below a field that explains itself** (#1085): some
  fields show a note only while they have the keyboard, such as **Format**
  in a video's settings, a source's link, **Always** in World and most
  choices of a channel. Clicking a control below one took the note away at
  once, the form moved up under the pointer and the click did nothing. The
  note now stays until the button is released.
- **A click at the edge of a field puts the caret there** (#1078): a click
  within a few pixels of a one-line field's left edge put it after the last
  letter. It now goes before the first, and at the right edge after the
  last.
- **Nothing is cut in a 640 px window in three more places** (#1078): the
  name of a scene's place, the age of a template's version and the reason
  beside its **Save**, and the last choice of a product's **Kind**, which
  was left alone on a second line.

### Composed scenes

- **The scene plan can propose composed scenes** (#474): with **Propose
  composed scenes** on in a channel's graphics (new channels) or in a loose
  video's settings, **Plan scenes** may bring back a title, a key number, a
  comparison, a list, a timeline or a quotation where the narration states
  one, already composed, for free. Bardo keeps a number or a quotation only
  when the narration or a confirmed dossier entry writes it; any other scene
  comes back drawn. Planning again also asks about the composed scenes you
  made or edited by hand. With the setting off, and in ads, the plan is asked
  for as before.
- **A composed scene shows its picture in every list** (#967): Scenes and
  Clips, the scene chat, and the editor's scene list and timeline show the
  last frame of its clip, with every element in place, instead of the icon
  of a missing picture. So does a video whose first scene is composed, on
  Overview and in Videos. In the editor and in those lists of videos,
  custom scenes and found footage now show a frame of their clip too. The
  editor's scene list says a composed scene's design instead of the image
  prompt it had as a drawing.
- **Scenes and Clips no longer draw themselves over and over** (#967) while
  the plan has a custom scene with a clip, which kept the processor busy.
- **Choosing a pose or a word by keyboard keeps your place** (#1048): in a
  composed scene's form, the keyboard went back to the top of the window
  after each pose or word chosen. It now goes on from the button that opened
  the list, or from the new pose's **Pick a word**.
- **The progress of several composed scenes no longer goes back after each
  one** (#1048): Jobs showed 100% at the end of each scene and then less. It now counts from
  the start all the scenes still to compose.
- **A product shot can become a composed scene again** (#536): **Composed**
  opened nothing on a scene with a product in it.
- **Changing a composed design keeps no blank lines** (#536): going to a
  design with fewer lines said that it had too many, when the extra ones
  were empty.

### Custom scenes

- **A drawing that moves, written for one scene** (#742): **Custom** joins
  what a scene can show, in every video but an ad. Say what the scene
  must show, see what writing it usually costs and the most it can, and a
  text model writes it, a browser on your computer films it for free, and
  its frames are checked and corrected, at most twice. The scene says who
  wrote it, who checked it, what the free checks found and where each
  number on screen comes from. Ask for a change in your own words and
  choose between the two versions; when a scene does not come out right,
  nothing more is paid and you decide what to do with the attempt. Only
  that check and your own eyes say whether a drawing is true.
- **Propose custom scenes** (#742), in a channel's graphics or a loose
  video's settings, lets the scene planner ask for some. It is off until
  you turn it on, and the plan never writes one by itself.
- **Settings › Custom scenes** (#742) shows the browsers that can film
  them, with a short, free test of each and what failed. **Scene
  writing**, among the choices of who does the AI work, picks a model of
  its own for them.

### 3D scenes

- **Relief maps** (#735): **3D** joins what a scene can show, in every
  video but an ad, once Blender passed its test. Type a place from the
  list Bardo brings, or a latitude and longitude, and how wide the map
  is; **Fetch the ground** downloads the heights once, and the map shows
  from above before any Blender. Names, a route and rising water enter on
  words of the narration, and the camera flies in, orbits, follows the
  route or looks across. Each survey the ground came from is credited in
  the post by itself.
- **3D models** (#735): show an object from a GLB or USDZ file of yours,
  with its movement, its light and up to four names that follow it. Bardo
  reads the file before Blender opens it.
- **Blender draws only when you ask** (#735), or when a run ahead you
  started gets there, and the time is said before. **Quick version** draws
  at half the size to judge the movement, **Draw 3D scenes** draws all
  that wait, and a drawing cut short goes on from its last good frame.
  Changing a name takes seconds and draws nothing again.
- **3D scenes a text model writes** (#736): pick **Written scene** and say
  what it must show, for objects and movements you have no file of.
  Blender draws three frames, which are checked and corrected at most
  twice; the clip is drawn for free when you ask. Ask for a change in your
  own words, use the new version or go back to the one before with its
  clip. The program runs isolated from your files and the network, and one
  that came in a package or a backup runs only when you draw that scene.
- **Write 3D scenes** (#736) writes all that wait, after both cost
  figures. A run ahead writes them too, and **Scene writing** picks the
  model.
- **Propose relief maps** (#735), in a channel's graphics or a loose
  video's settings, lets the scene planner propose some. It is off until
  you turn it on.
- **The privacy policy says what fetching the ground shows** (#735): Amazon
  sees your address and about where the map is. Bardo asks you to accept
  the new version.
- **The privacy policy says what having a 3D scene written sends** (#736):
  its text, its narration, the program and three frames go to the provider
  that writes. Bardo asks you to accept the new version.
- **Test Blender in Settings › 3D scenes** (#734), the first part of
  scenes drawn in 3D by the Blender on your computer. The tab finds it,
  runs it isolated from your files, your passwords, your screen and the
  network, tries to get out of that isolation, and draws a small map on
  each graphics card. It says which step failed, and its report can be
  copied without your user name in it.
- **Test Blender no longer blames a full disk by mistake** (#975): a file
  that could not be read for a moment while Bardo counted what a drawing
  wrote was reported as a full disk. Bardo looks again first, and says
  what it could not read if it still cannot.

### Strategy

- **Research measures videos as long as the channel's** (#857): under 4
  minutes for a channel of Shorts, 4 to 20 for one of long videos, at
  the same quota. The other length can be picked and researched too.
  A niche keeps one result for each, every result says which it
  measured, and one from an earlier version says it is of any length.
  Ideas, the ideas and their ranking read the one of their format.
- **From a niche to its ideas** (#857): **Suggest ideas** on a result
  opens Ideas with that channel and niche picked. Nothing is asked for
  until you press **Suggest ideas**.
- **Ideas for a Short or for a long video, each with its first line**
  (#859): Ideas asks which format the ideas are for, the channel's own
  to start with, and asks Claude for ideas that suit it, on the research
  of that length. Each idea comes with the words its video opens with,
  shown on its card and edited with the rest; the script opens on them,
  and the video starts in the idea's format. An idea you write may have a
  first line or not. A niche not researched for the format says so, with
  a button to research it.
- **The ranking asks whether an idea would hold a viewer** (#859), from
  its first line. Priority now weighs holding a viewer 30%, fit 30%,
  trend 20% and room left by competition 20%, with past performance's
  share as before. Ideas you already have keep their reasons and say they
  have no first line; the other three weigh in the same proportions, so
  some may change places. The privacy policy says what of an idea is
  sent, so Bardo asks you to accept it again.
- **Ideas learn from your channel's own results** (#860): **Suggest
  ideas** now tells the provider that writes the ideas how your last
  videos did in their first week, 40 at most, so it proposes more of what
  the best ones share and copies none of them. A line under the button
  says how many videos count; with none, the request is as before. The
  titles, niches and views of your own videos go to that provider, and
  the privacy policy says so, so Bardo asks you to accept it again.
- **From an approved idea straight to its video** (#964): on Ideas, the
  line that says the video started has **Open video**, and so does the
  card of every approved idea. The rows of **Videos**, in the panel, open
  their video too, with a click or with Tab and Enter. An approved idea is
  no longer told to be ranked, and "Idea added…" goes once that idea is
  ranked, approved, edited or discarded.
- **Research counts its cost in searches** (#892): YouTube now gives a
  project 100 searches a day by default, apart from its 10,000 units for
  other calls, so Research says how many of the 100 a run uses, one per
  niche that is not cached, instead of about 102 units each. The tour and
  the guide say the same. In a narrow window, **Older than 7 days** no
  longer touches the line above it on a result.
- **Research says when it kept its numbers** (#1019): **Run research** with
  every niche less than 7 days old ended with nothing on screen. A line now
  says that Bardo kept the numbers, how old they are, and that **Refresh
  all** fetches new ones.

### Performance

- **The chart of a channel's views can be read** (#872): it takes the
  whole width of its card, from zero, with its dates under the first and
  the last reading, the highest one on its scale and the last one
  written over it. Point at a reading, or move with ← and →, to see its
  views and its moment. Under four syncs the card lists the numbers and
  the change instead. A post's own chart works the same way.
- **Posts compare at a glance** (#872): each has its video's picture and
  its views over a bar measured against the most viewed post, and the
  list goes by **Newest** or by **Most viewed**. **Hidden** stands on the
  line of the numbers beside it.
- **Performance tells the channel first, then the post** (#974): the chart
  of the channel's views stands under its figures, and the post picked in
  the list follows, coming into view when you pick it. A post says once
  that it went up and when. A channel with no post shows only what to do
  about it, and in Palco a narrow window has the figures two by two.

### AI models of each video

- **Each video can have its own models** (#607): a video's settings have an
  **AI models** group that picks who writes it, who draws its pictures, who
  animates its clips and who draws its motion guides, each with its price.
  Until you pick, a video follows its channel and nothing changes. A model
  you picked shows beside the video's name, counts in what the whole video
  will cost, and applies to what is made from then on; what is made, and
  pictures and clips in the queue, stay.
- **A channel can have its own text model** (#607), beside its picture and
  video models, so one channel can be written by Claude and another by
  OpenAI or Gemini.
- **AI models of each video**, under Settings › Who does the work, set to **Always
  the channel's** makes every video with its channel's models (#607).

- **Texts on screen name the AI you picked** (#1055): about seventy texts,
  tours included, said that Claude writes, researches or answers whoever
  was picked. They now name the provider in use, the video's own when it
  has one, and the picture model where they tell who draws. A reply in a
  scene's chat keeps the name of who wrote it, and a failed job says
  which provider gave the answer it could not use. The guide says *the
  text model* instead of a name.

### AI checks

- **What was written can be checked by another model** (#787): **AI
  checks**, under Settings › Who does the work, picks who checks a script against
  its dossier, an ad's script and post texts against its claims, and the
  media found. It starts as **Same as the writer**, as before. Each choice
  shows what checking one script costs. A channel and a video can pick
  their own.
- **Each provider is paid for its part** (#787): when one model writes and
  another checks, the estimate adds both, each goes on its own key or plan
  and budget, and Costs has a line for each. A missing key is named before
  anything is sent, and no other model checks in its place. A run ahead
  halts there too, and says it is the model that checks.
- **Each check says which model made it** (#787), beside its date, the
  media review and the check of post texts included.
- **Motion guides are checked by the same model** (#788): with another
  model under **AI checks**, it looks at the guide's contact sheet and says
  what is wrong, and the model that wrote the guide corrects it, once. The
  line under **Make a motion guide** says the usual cost, the most it can
  cost and who checks. With **Same as the writer** nothing changes.
- **A motion guide stopped midway pays only for what is missing** (#788),
  also when its first answer was not a valid guide, and running it again
  says what is left to pay.
- The privacy policy says what a second provider is sent, a motion guide
  included, so Bardo asks you to accept it again before using YouTube
  (#787, #788).
- **A script can be read for how it works, not only for its facts**
  (#790): the **Script check** card has the model of your AI checks read
  the script sentence by sentence and leave notes on the opening, the
  order, repetition, what drags, what is hard to say, promises not kept,
  the ending and wording that sounds machine-made. It does not judge
  facts, and says when nothing else does. A version in another language is
  read beside the script it came from. Nothing changes by itself.
- **Write again with these notes** (#790) sends the notes you left open to
  the model that writes, and the new script waits for you to accept it.
  **Dismiss** puts a note aside.
- **Checks that run by themselves** (#790), on a channel and on a video:
  each new script is checked when its writing ends, with the price in the
  same estimate. Off until you turn it on. One that no longer fits the cap
  or the budget does not start, and says why.
- The privacy policy says what the script check sends, so Bardo asks you
  to accept it again before using YouTube (#790).
- **The scene plan can be read before you pay for its pictures** (#793):
  **Scene plan check**, over the scenes, has the model of your AI checks
  read each image prompt beside what its scene says, for a prompt that
  shows something else, two scenes in a row that would look the same,
  someone or somewhere described two ways, text or other things image
  models do badly, and one picture kept for too long. The notes stand over
  the prompt, and **Edit prompt** opens it; nothing is rewritten.
- **Only the scenes you change are read again** (#793): editing a scene
  clears its notes and no other scene's, and a check that stopped goes on
  with what is left. **Check each new scene plan** runs it by itself after
  the planning, with its price in what you see before you start. Off until
  you turn it on.
- The privacy policy says what the scene plan check sends, so Bardo asks
  you to accept it again before using YouTube (#793).
- **The drawn pictures can be looked over by AI** (#791): **Picture
  check**, over the scenes, has the model of your AI checks look at each
  picture beside what its scene says, its prompt and the portraits it was
  drawn with, for the wrong scene, extra fingers, deformed faces, broken
  text, watermarks, a character unlike the portrait and things out of
  their time. A scene with a note reads **To look at**, and the notes
  stand under its picture. **Change this picture** opens the scene's chat
  with the note written in it; nothing is sent until you send it.
- **Each picture is paid for once** (#791): a check that stopped goes on
  with the pictures left, and one drawn again is the only one read again.
  **Check each new picture** runs it by itself after each drawing, with
  the price in the same estimate. Off until you turn it on.
- **Before animating, serious notes are named** (#791) beside the price of
  the clips. You can animate anyway.
- **Who checks pictures and clips** (#791, #792), under **AI checks** in
  Settings › Who does the work, picks the main or the quick model of the provider
  that checks.
- The privacy policy says what the picture check sends, so Bardo asks you
  to accept it again before using YouTube (#791).
- **The clips can be looked over by AI** (#792): **Clip check**, over the
  scenes of the Clips stage, has the model of your AI checks look at five
  frames of each clip beside the picture it started from and the motion you
  asked for, for faces and bodies that change, things that appear, vanish or
  merge, another motion, a frame that leaves the picture and broken text.
  Edited clips and AI bridges are read too. It sees frames, not the video,
  and says so. The notes stand under the scene's clip, or under the bridge
  in the editor, and **Change this clip** opens the scene's chat with the
  note written in it; nothing is sent until you send it.
- **Each clip is paid for once** (#792): a check that stopped goes on with
  the clips left, and a draft's final shows the draft's notes instead of
  being read again. **Check each new clip** runs it by itself after each
  clip, with its price in what you see before you start. Off until you turn
  it on.
- The privacy policy says what the clip check sends, so Bardo asks you to
  accept it again before using YouTube (#792).
- **A narration can be compared with its script, word by word** (#795):
  the **Narration check** card lists the words skipped, repeated, added or
  said otherwise, sentences cut short and long silences, each with its
  time and **Play from here**. What reads the same aloud, such as "1943"
  or "US$ 5", gives no note. A narration by a Google voice was already
  heard, so its check sends nothing; any other is heard once by the
  provider picked under Transcription, at the price shown first. It can
  also run by itself on each new narration, off until you turn it on.
- The privacy policy says what the narration check sends, so Bardo asks
  you to accept it again before using YouTube (#795).
- **The post texts can be read before they are posted** (#796): **Check the
  post texts**, on the Publish stage, has the model of your AI checks read
  every network's title, description and tags, the thumbnail and the
  chapters beside what is said in the video. It leaves notes on promises
  the video does not keep, a title and thumbnail that say the same thing, a
  wasted first line, tags about something else, misnamed chapters, a tone
  that does not fit the network, slips and thumbnail text hard to read
  small. **Edit** goes to the field. Only what you change goes out of date,
  and no export or upload waits for the notes.
- **One check for a whole batch of highlights** (#796): **Schedule…** checks
  the texts of all the videos as one job, with one price, and the price of a
  new set of texts can include its check, on a channel or a video that turns
  it on.
- The privacy policy says what the post texts check sends, so Bardo asks you
  to accept it again before using YouTube (#796).

- **The entries a research wrote can be checked against its notes**
  (#794): in a dossier's Entries tab, **Check the entries** has the model
  of your AI checks read each waiting entry beside the research notes it
  was written from. It marks the rows where no note holds the entry, where
  the notes say otherwise, where a number, a date or a name differs, where two
  entries contradict each other, and where a myth is marked as fact. It
  reads the research notes and not the pages, and says so. It confirms and changes
  nothing.
- **Confirm all waiting** (#794) now passes over the entries with a serious
  AI note still open too, and says how many. Each can still be confirmed on
  its own row.
- **Check the entries of each research** (#794), under **Checks that run by
  themselves**, does it when a research ends, with the price in the same
  estimate. Off until you turn it on.
- The privacy policy says what the check of a dossier's entries sends, so
  Bardo asks you to accept it again before using YouTube (#794).

- **A text model can write a scene as a page, and correct it** (#741): the
  second part of custom scenes, still with nothing on screen to start one.
  Bardo has the model write the page, refuses what it does not allow, films
  six frames and has a model look at them, with two corrections at most.
  Each call is paid once, even if Bardo closes halfway. New timings or new
  colours film the scene again for free. One that does not come out right
  goes back to what it was and pays nothing more. A run ahead takes the new
  steps too.
- The privacy policy says what writing a custom scene sends, so Bardo asks
  you to accept it again before using YouTube (#741).

- **A character of the World can have a pose sheet** (#823): the first part
  of posed characters. Nano Banana 3 draws the character at rest, then in
  other poses, then with its mouth open, on a see-through ground. Each of the
  three steps shows its estimate and waits for you to keep the pictures
  before it. Each picture is paid once, even if Bardo closes halfway, and one
  refused or lost can be asked for again. A copy, a linked copy, a project
  file and a backup carry the sheet.
- **The pose sheet has its section on World** (#824): on a saved character,
  look by look, **Pose sheet** walks the three steps, each button with its
  price. Pick a pose to see it large, with its mouths laid over it still or
  speaking; keep, discard, draw again or remove it, and describe poses of
  your own. Drawing a pose again says what its mouths will cost too, and the
  section says what to look at in a picture, what was refused and what may
  have been charged. Without a Gemini key, or with your pictures drawn by
  another model, it says what is needed and what it costs. An item file
  leaves the sheets out, and says so when it is saved.
- The privacy policy says what drawing a pose sheet sends, so Bardo asks you
  to accept it again before using YouTube (#823).
- **A composed scene can show a character that talks** (#825): Bardo
  draws the character of a pose sheet standing in the scene, changing pose on
  the words you pick, its mouth moving with the narration, over a place of the
  World or the channel's graphics, with a title and up to three lines beside
  it. It is made on your computer, for free, and laid out for each shape,
  the export for ads included.
- **A new pose reaches the videos that show it, and only those not out yet**
  (#825): keeping one composes their scenes again, for free. A video that
  was published or exported keeps the pictures it went out with until
  **Follow the channel's again**.
- **What a scene shows cannot be removed by accident** (#825): removing a
  pose, a sheet, a character or a place that a composed scene uses is
  refused, naming the videos. Archived videos do not hold it, and keep their
  pictures. A project file carries every picture its scenes show, global
  ones included.
- A global item of the World can have its picture drawn before any other
  global file exists: on a new installation Bardo refused, saying that the
  folder was not found (#825).
- **Character joins the designs of a composed scene** (#826): pick who
  stands in the scene, put each pose on a word, choose its side, whether its
  mouth follows the voice and what is behind it, and write a title and up to
  three lines if you want them. The preview follows as you change it, and it
  is free, ads included. With no character ready, the form says how to draw
  one and opens the World there; for one drawn in another style, it offers
  the sheet in the video's style or the way to draw it.
- **Bardo says when a character needs you** (#826): the World says how many
  scenes keeping a new pose composes again, a scene says which of its
  pictures is missing and whether that holds the render, and the editor and
  the render review say when a mouth does not follow the voice because the
  clip or the narration was moved.
- **The scene plan can stand your character in a scene** (#827): with
  **Propose composed scenes** on, a character picked in Who appears whose
  pose sheet in the video's style has two poses or more in use may open the
  video, ask the viewer something or comment, changing pose on the words the
  plan picks, with the picture of the scene's place behind it. It is composed
  for free, opens in the same form and turns back to Drawn in one click. With
  no such character, and in every ad, the plan is asked for as before.
- The privacy policy says that planning scenes sends what those poses show,
  so Bardo asks you to accept it again before using YouTube (#827).
- **A pose sheet can be drawn by OpenAI's models** (#828): before the first
  pose is kept, **Model** offers GPT Image 2.6 Sunburst and Flare beside
  Nano Banana 3, which stays where every sheet starts. The two say *not
  compared yet*: nobody has compared them at keeping a character the same
  from pose to pose. The price follows the model, and the first pose you
  keep settles it for the whole sheet.
- Bardo asks OpenAI not to keep the requests that send it a picture, for
  every picture drawn from another (#828). OpenAI kept them for 30 days.
- The privacy policy says that a pose sheet may be drawn by OpenAI, so
  Bardo asks you to accept it again before using YouTube (#828).
- **A refused check is forgotten once you come back from Settings** (#1036):
  "its key is not saved" stayed under the button after you saved the key or
  picked another model.
- **A highlight's card and the question under it show one length** (#1036):
  what is left to read was not the same in the two.
- **Ask Bardo's *Show me* lights *Make the final*** (#1036): an answer about
  drafts could only open Clips.
- **A time typed while you line a file up with its link is the one that
  plays** (#1036): *Play* went on from the moment before it until you left
  the field.
- **The player of a source keeps its buttons in the window** (#1036) with the
  large picture, in a large interface or a narrow place.

### A Short's first ten seconds

- **A Short opens faster** (#862): until second ten, its scene plan changes
  the picture about every 2 to 4 seconds and the first scene shows what the
  first words say; after that, and in long videos, scenes last 4 to 8 seconds
  as before. A video with a length of its own opens the same way. A scene
  still starts at a sentence, so the script of a Short is asked for short
  sentences at the start. This holds for every plan made from now on; a plan
  you already have does not change. An image prompt template you never edited
  moves to the new default, and one you did can place `{{scene_pace}}`.
- **The animated hook is made with Kling 3.0 at 1080p** (#862), in new
  videos: sharper, and at each scene's own length from 3 seconds up, where
  Kling 2.6 at 720p made 5 or 10. **It costs more:** the hook of a new video
  takes about US$ 1.10 to 1.40, where it took 0.40 to 0.65, and a Short draws
  one or two pictures more. If you set a cap or a budget of your own close to
  what a video used to cost, a new video may reach it and Bardo will ask
  before going on. The price beside each mode, and a run ahead's, already
  count it.
- **A video already started keeps Kling 2.6** (#862), in its hook and in its
  price. Its settings say so, with what the whole video would cost on the new
  model and a button that moves it. For the old model in a new video, pick
  Kling 2.6 at 720p under **Models**, or a cheaper mode.

### Opening text on Shorts

- **A new Short opens with its first line on screen** (#863): for 3 seconds,
  near the top, the first line of its idea shows over the picture, shortened
  to what fits, for whoever watches with the sound off. It keeps clear of
  the captions, the credits and what the networks draw. **Text and rhythm**,
  a new tab of the editor beside Scenes, changes what it says, keeps it on
  the whole time or turns it off, each in one step of Undo, and says so when
  the line only repeats the first caption. It is free.
- **The videos you already have do not change** (#863): they, long videos
  and ideas with no first line start without it, and so does a Short that
  opens on a composed or custom scene, which has text of its own. You can
  turn it on in any of them.
- **A version in another language gets it adapted** (#863), with the script
  and in the same request. The privacy policy now says what making a version
  sends, so Bardo asks you to accept it again before using YouTube.

### Three titles for YouTube

- **Write metadata brings three titles for YouTube** (#861), written for a
  Short or for a long video, each taking its own road: what is at stake, the
  question the video answers, and its strongest fact said plainly. The
  decision engine (JEV) picks the one your audience would choose and the
  video pays off, and it goes in the field. The others are under it, with
  **Use** beside each, and stay there when you pick one or type your own.
- **Nothing waits for the pick** (#861): with no TypeSafe key, or when the
  engine does not answer, the first title is used. The pick is in the price
  of the button and costs well under a cent. The privacy policy (version 52)
  says what the engine reads.
- **A long video's titles can be copied for a test in YouTube Studio**
  (#861), which compares up to three and keeps the one with the most watch
  time.
- Ads and highlights still get one title. A metadata template you edited
  keeps its text, and one that brings a single title works as before.

### Capture

- **Play your recording on Capture, with the takes on its wave** (#972):
  the recording plays at the top of the stage, picture and sound, from a
  light copy made once. Each take has a mark where it starts, and
  selecting it goes to that take. The three cards that stood there are
  one line: the file, the voice, what the performed takes cost against
  the cap, and the test take.
- **Each take shows its picture and where it stands** (#972): *Control
  video to approve*, *Prompt to write*, *Draft to review*. The button of
  its next step stands out near its words, since the steps that are done
  fold into one line, and one that is off says which step comes before it. A recording whose file is gone says so, and its takes stay.
- **Capture keeps the player in sight** (#879): selecting a take's mark
  scrolls towards the take only as far as the recording's player stays on
  screen; a line under the wave names it, and **Go to the take** goes all
  the way. **Open the edit**, under a take in use, opens the editor on its
  Media tab, where the clip is. A take is no longer offered **Analyze**
  when the recording's file is gone.
- **The info mark of a take's paid button stays beside it** (#1047): it
  wrapped alone to the next line when the line was short.
- **Each take says its name to a screen reader** (#539): the buttons of a
  take are in a group called "Take 1", "Take 2" and so on, so two
  **Approve** buttons can be told apart.

### Render and Publish

- **Typing a publish date no longer closes Bardo** (#1091): on Windows, a
  year typed a digit at a time closed it at the third one.
- **Watch the video on Render, Publish and a highlight's page** (#905):
  Render plays the video as it is now for the network picked, in its shape
  and with its captions and credits, without rendering anything; once that
  network's file is made and up to date, it plays the file, and the title
  says which. Publish plays the file that will be posted, with the post's
  texts. A highlight plays beside its settings and changes with them.
  **Open the edit** opens the editor at the same moment.
- **Render's count is what you ticked** (#874), whatever holds the render.
  The line says what it waits for ("4 of 5 chosen · waiting for 2 scenes")
  and has the button that settles it: **Compose now (2)** composes the
  scenes and the end card, for free. A scene that needs you has a line of
  its own, with a button that opens it.
- **One checkbox for each network** (#874), in the list, on Render and on
  Publish. The panel beside it says **Included** in its heading.
- **Write all again and Write this one again** (#874): Publish can now
  write one network's title, description and tags again and leave the other
  networks as they are, with the price in the button. Both ask first when
  they would replace words of yours, also the ones not saved yet.
- **A network's panel starts with its post** (#874): the thumbnail, the
  title or caption cut about where a phone cuts it, and the account. The
  networks do not publish where they cut, so it is an approximation.
- **Publish says its figures in one line** (#874), over the networks. In a
  narrow window it wraps between words, and so does the title of an AI
  check's note, whose buttons go under it when there is no room beside it.
- **Bardo says when a video has no music, thumbnail or chapters** (#856).
  The render review warns of a narration with no music under it, the
  editor's empty music track has **Go to the music**, and the Narration
  stage offers the music once there is a narration. On Publish and in the
  upload review, a long video's YouTube post says which of thumbnail and
  chapters it goes without, with a button to each card. A run ahead goes
  past them and lists them with what you have not seen. Nothing waits for
  any of them; muting the empty music track, or leaving the chapters out,
  says it is on purpose.
- Chapter names wrap in a narrow window, where they were cut to a few
  letters, a network's row has no blank line in the monospace themes, a "?"
  no longer stands alone on a line of a list, and the question past a
  video's cap says when the step adds nothing to it (#856).
- **A question about the budget opens under its button** (#934): writing a
  long video's chapters, or its thumbnail's text or background, past a
  budget or the video's cap asks right under the button pressed, and the
  card scrolls to show the question whole. It opened higher in the card,
  out of sight in a narrow window.
- **A button that cannot do its work says why right under it** (#871):
  **Write chapters**, **Write with Claude**, **Draw a background**,
  **Apply** and **Save thumbnail** said it at the top of their card. And
  **Draw a background** takes the prompt as you typed it: one not applied
  yet was refused as if there were none.
- In a narrow window a video's stages draw closer together before the last
  one is cut, so its eye shows whole, and the month's spend on the Overview
  steps down in size to stay on one line (#934).
- **Publish starts with publishing** (#984): right under the picked
  network's name, one line says where its post stands and one button
  leads: **Open Render**, **Review upload**, **Export**, the field for the
  post's link, what a scheduled, stopped or failed upload offers, or
  **Open post**. **Export** there exports that network alone, and a network
  whose account is not connected has **Connect the account** beside it.
  What the network asks you to say about synthetic content, and a missing
  thumbnail or chapters, are said there too; the texts, the chapters, the
  thumbnail and the file that goes out come after.
- **Publish no longer says Ready for a file that is gone or out of
  date** (#962): a network whose rendered file was moved or deleted says
  **File gone**, cannot be exported or uploaded, and has **Open Render**
  to render it again; on Render its box comes ticked. A file rendered
  before the edit or the preset changed says **Out of date** and still
  exports as it is, once you confirm how many of the chosen files are.
  The stages and Overview say the same, a run ahead renders a file that
  is gone again before it exports, and Publish's tour speaks of the file
  before the texts, which a narrow window shows without it.
- **Publish keeps the post inside its panel in a narrow window** (#994):
  in Palco at 640 px wide, the caption, the tags, **Copy** and **Write
  this one again** ran past the right edge.
- **A post that Bardo will send takes another time** (#879): a Reel or a
  post on X scheduled in Bardo has **Change time** beside **Stop**, as a
  video scheduled on YouTube has. If its file was already sent ahead, only
  the time changes. While its account is not connected, the post says so,
  since it would fail at its time.
- **Publish says what is true of each post** (#879): an export older than
  the last change to the video says so, with **Open Render** beside it; a
  video scheduled on YouTube no longer asks first for an account it does
  not need to go public; a post that is up offers **Upload again**; and a
  refusal is not said twice. When every network left has to be rendered
  again, the Publish stage says so. Render no longer suggests an account to
  upload to Kick, which Bardo does not upload to.
- **Mark as posted leads to the link** (#1019): with no link pasted, or one
  that is not a post on the network, the keyboard goes to the field and the
  reason is right under it. **Change link** opens with the keyboard in it,
  Enter in it saves the link, and the keyboard goes on to **Open post**.
- **Saving one network's settings keeps the choices of the others**
  (#535): on Render, it ticked again the networks you had left out.
- **Changing what a file may be used for is known at once** (#534): after
  a file was declared on another basis under Dossier › Media, Render and
  Publish went on saying the video was up to date until something else
  changed. They now say it is out of date as soon as the basis, a declared
  file or a credit on screen changes. When the change is refused, the
  reason shows in the form, over its buttons, and no longer at the top of
  the tab, out of view.
- **A dossier no longer says it is busy once it is not** (#534): a change
  refused while a research ran left its message there after the research
  ended, and the line under Open questions was cut short in a narrow
  window.
- **A research that cannot start says why beside its button** (#534): with
  no key saved, **Research** and the story bible of the dossier wrote the
  reason at the top of the page, out of view, and seemed to do nothing.
  An open question that is refused says why in its card, too, and the card
  says when it is full.
- **Ctrl+K opens the row lit for what you typed** (#534): with the pointer
  left where a row of the results came to be, Enter opened that row in
  place of the first.
- **A provider that stops for its quota is not taken for YouTube** (#534):
  the reason of a stopped job spoke of YouTube's daily quota whoever the
  provider was. It now says to check its plan and credit, or to retry later.
- **The dossier's tour opens the tab of each step** (#534): with the
  entries on screen, the steps about the marks and the research lit the
  whole page. What was said on a tab also goes when you open another, and
  *Facts and fiction together* is no longer as wide as the card.
- **Performance says all posts are synced only when a sync has read each
  one** (#534).
- **A missing key is asked for only where it is missing** (#534): after
  Scenes asked for the key that plans them, the other stages of the video
  went on asking for it. And with OpenAI writing, Bardo now says "Save your
  OpenAI key", not "a OpenAI key".
- **Publish says why, and where** (#537): playing every check of the stage
  found small faults, now fixed.
  - An upload a network refused as it was sent, as a duplicate for one, shows
    the network's own reason, and one refused for a missing permission says
    what to check on that network, in Jobs too, where it spoke of a key.
  - An account that cannot be removed while it is connected says so in its
    own card, not at the end of the page.
  - After you confirm an upload in a long review, how the post goes comes
    into view. So does the field that keeps it from starting: a
    cover, a time or a brand account typed wrong.
  - An upload that just ended no longer reads for a moment as failed
    inside Bardo.
  - TikTok's limit of drafts says when the next one can go also under a
    draft already sent.
  - The time zone under a post's date is the one of that date, on either
    side of a clock change.
  - **Edit** on a note about the thumbnail or a chapter brings its field into
    view, and **Enter** saves a chapter's name.
  - The stage looks for the rendered files again each time it opens, and no
    longer says twice that a thumbnail is saved.
- **Export for ads makes the depth it draws with** (#537): an ad whose
  camera move uses depth failed in the shapes for ads when its depth maps
  were not made yet. A still whose depth cannot be read goes without it, and
  the export says how many.
- **Costs follows the month** (#537): left open over the turn of a month, it
  opens on the new one. A month you picked stays.
- **Overview follows a job that ended** (#537): now and then it went on
  saying that Bardo was working on a video whose post was already up, until
  you opened another place.
- **Why a recording was not imported is in view** (#537): on Narration, a
  recording or a capture that could not be imported, for want of a key for
  one, said so at the top of the page, out of sight of the button.
- **The Guide's tables keep words whole** (#537): a short column beside a long
  one broke "Instagram" in two.
- **An account whose access was taken back says so once** (#537): after
  **Check**, its card gave the same reason twice. And the steps to generate
  Instagram's token, in the Guide, no longer count step 3 twice.
- **A double click on Change time leaves the keyboard on the date** (#537):
  its second press took it away, and what was typed went nowhere.
- **A scheduled Reel says its time while Instagram processes it** (#537): it
  said that Bardo would publish it as soon as it was ready. X the same.
- **The question before a render or an export takes the keyboard** (#536):
  Enter answers it, and **Go back** gives the keyboard back to the button
  that asked. Before, Tab went round the whole window to get there.
- **The sound stops when you leave Render or Publish** (#536): going from
  one to the other left the video playing.
- **A full disk says so** (#536): a render, a backup or a file for an ad
  manager that runs out of room says that the disk is full, and no longer
  that something went wrong inside Bardo.
- **Small defects found by the QA of ideas, dossier and posts** (#1069):
  what an open *n left out* or **Details** says goes with its button as
  the page rolls it away, and a tooltip goes as the window changes size.
  **Edit motion** in Clips and **Write my own idea** roll to the field
  they open. In the Render tour, *This video's settings* and *The last
  file* roll into view and light up. At 60 media terms, **Add term** says
  why it is gray. In the Guide, *On this page* marks the section on
  screen. The upload no longer says the synthetic content is disclosed
  while its box is off. A Reel with no numbers two days after posting
  says Instagram still gives none, and one no longer found says only
  that.

### Clips and highlights that say one thing

- **A source with no sound no longer contradicts itself** (#1075): the
  list says **No sound** where it said *Partly read*, its open highlight
  says that there are no words in it, and the render review says
  **Captions: None** where it said *On*.
- **A YouTube video that Google cannot open is told as one** (#1075): a
  search by link that Google refuses says that the video may be private,
  unlisted or gone, in place of "an answer Bardo does not understand".
  Google's own words stay under **Details**.
- **Amounts under a cent read well inside a sentence** (#1075): no more
  *about under $0.01*, and a budget or a cap that small is told as it was
  set, as in *$4.20 of the $0.002 budget*.
- **Smaller words** (#1075): a job for one clip or one image says *The clip
  was not made*; a 480p draft is named at 480p, not at its model's full
  size; a clip that failed says **No new clip**, since the scene may still
  have one; and in Portuguese the camera's move is **Movimento da câmera**,
  apart from the **Movimento** of the picture.
- **What is said never leaves a question mark alone on a line** (#1075):
  the last word goes with it.
- **The large picture leaves room for the transcript in a small window**
  (#1075): it covered the transcript and part of the tabs.

## 0.9.0

### Clips

- **The video's estimate counts drafts and their finals** (#617): when a
  channel makes 480p drafts first, the whole-video estimate under
  Production and spend counts each clip left to make as its draft plus
  its final, and a draft already made, waiting for review or still being
  made as the final it owes while its model can make one. Clips and the
  Overview's next step say the drafts' price and what their finals will
  add, and each scene's line gives its final's price beside the draft's,
  so a draft is never shown as the whole cost of a clip.
- **References on the Higgsfield API and Kling direct** (#619): two new
  clip models take the scene's references (the cast's portraits, the
  product, the place, the objects) beside the scene's picture as the first
  frame: **Kling O3 Reference** on the Higgsfield API and **Kling 3.0
  Omni** (720p or 1080p) with a Kling key, each up to seven pictures with
  the frames counted among them. They are new choices; the models you
  picked stay as they were and still go without references, since their
  providers document none.
- **Seedance clips straight from BytePlus ModelArk** (#679): the BytePlus
  ModelArk key that performed takes use now makes scene clips too, with
  **Seedance 2.5 Flash** (720p), **Seedance 2.5** (1080p, with 480p
  drafts it finishes itself within 14 days) and **Seedance 2.0** (1080p).
  They take the scene's references: ModelArk takes frames or references,
  never both, so with references the scene's picture goes as the first of
  them (up to 30 pictures on Seedance 2.5, 10 on Flash, 9 on 2.0), and a
  clip that must start or end on an exact frame goes with its frames and
  without references. Every picture goes inside the request, so nothing
  is put in your bucket. They are new choices, listed after every other
  provider's; the models you picked stay yours.
- **Three-view sheets** (#680): a person of the cast with a portrait can
  have a **three-view sheet** drawn (front, back and a close view of the
  face), from the portrait and only when you press **Draw sheet** on the
  person in Scenes, with its price shown first. The person then goes with
  a scene's clip as the sheet in place of the portrait, on the models
  that take references; the scene pictures keep being drawn from the
  portrait. A new portrait or description lets the sheet go, and
  **Remove sheet** goes back to the portrait.
- **Change a motion guide in the chat, and fix one shot** (#645): with a
  motion guide, **Adjust with AI** on Clips opens even before the scene
  has a clip and may offer **Change the motion guide**: the guide is
  written again from the current one and your request, checked the same
  way, drawn with the renderer that drew it, and waits for your approval.
  A guide of several shots lists its **Shots**; once it is approved and
  the scene has a final clip, **Fix this shot** makes a clip of only that
  shot's length, from the clip's own frame where the shot starts and with
  that shot of the guide, and joins it into the clip in place of that
  stretch. The joined clip waits for your review, and its notes name the
  shot and the guide.
- **The motion guide's panel on Clips reads in one piece** (#686): the
  contact sheet takes the sheet's own shape, with no empty bands above
  and below it; the guide's state (waiting for your approval, or
  approved) is a whole sentence that wraps in a narrow panel where it
  used to be cut; and in **Shots** every **Fix this shot** stands at the
  end of its row, beside the shot where both fit and under it where they
  do not, with a shot's own reason for not being fixable under that
  shot.

### Products

- **Ads for an audience you describe, without a channel** (#692): a
  global product's Ad angles tab now asks **For** whom: the open
  project's channels, or, under **No project**, audiences you describe
  with **New audience…** (a name, who they are, a language, a country
  and, if you want, a global narrator). Angles for an audience read it in
  place of a channel's audience and run on Bardo's own keys and budget,
  under no project, even with a project open. Approving one asks which
  channel's settings to start from (or a new channel's defaults), then
  starts a 30-second loose ad under **No project** at its Brief stage,
  with the audience's language, country and narrator. The angle then
  says where its video is: **Open the video**, or **Approved · video
  deleted**. Duplicating, bringing into a project or sharing a product
  leaves its audiences behind.
- **Loose ads all the way to their files, and into a project** (#693):
  with **No project** open, Videos has **New ad…** beside New loose
  video: it lists the global products ready for an ad and opens the one
  you pick on its Ad angles tab, on its first audience or on New
  audience…. A loose ad goes through every ad stage, from the ad script
  and its claims check to the end card, and exports a folder for every
  network with each network's disclosure reminder, after the ad review,
  plus the placement exports. **Move to a project** now takes a loose ad
  and keeps it an ad, with its brief, claims and angle; the angle stays
  on its audience as **Moved to Project › Channel**, and says so while
  that project is archived. A project package, and what Bardo keeps of a
  deleted project, carries each moved loose ad's angle and audience, so
  the video stays an ad on another computer; there the audience shows
  read only on the product, which became the project's own.
- **The audience form opens where you asked for it** (#696): New
  audience… and Edit the audience open the form inside Propose angles,
  under For, in place of the audience line and the run's buttons, and
  bring it into view; while a new audience is described nothing of the
  one picked before shows. The audience's Edit and Delete wait in its
  line's ⋯ menu, a field's error takes its hint's place, the Country and
  Narrator lists search in your language (Language and Settings from
  need no search box), the chosen channel or audience shows as a
  selection in every theme instead of a grey button, and the open
  project's name captions its channels when audiences show too.
- **New ad… lists products as rows, on the list only** (#698): New
  ad… shows each ready product as a row with its kind and how many
  audiences it has (or *No audience yet*), picked with a click or the
  arrow keys and Enter, and a long name ends in "…". With no product
  ready the card says why and offers **Open Products**. New loose video
  and New ad… stay on the loose videos' list and no longer show over an
  open video; in a narrow window New ad… is the first row of the ⋯ menu,
  so the list's title keeps its room. The forms over the list or a video
  are no wider than what is under them, the Ad mark shares the format's
  line on Palco's cards, and Move to a project says a loose ad stays an
  ad.
- **A settings file carries each product's sheet** (#314): with its
  brief go the sheet's text, every claim with its source and where it
  stands, and the pages read. A product the file adds arrives with its
  sheet; for a product it replaces, the file's sheet is added to the one
  there the way a research adds, so nothing held changes and a claim
  rejected there stays rejected. Each claim arrives as it left: confirmed
  stays confirmed, waiting still waits. A product whose sheet is being
  filled here is not imported with the file's sheet, and a sheet this Bardo cannot read is listed
  and left out while the brief comes in. Files made before still import.
- **Product shots follow an image's kind and its real transparency**
  (#320): marking a product's image again as a photo or a screen now
  marks the ad pictures that show it **To compose**, the end card
  included, and composing them again, which is free, sets the image the
  new way (a screen in a device, a photo as a card or cut out). And a
  photo is **Cut out** only when at least one of its pixels is
  see-through: Bardo reads the pixels once, as the picture comes in, so a
  photo saved with an alpha channel and nothing see-through is offered
  only the card. Pictures you already have are read once the first time
  this version starts, and ad pictures composed before it read **To
  compose** once: compose them again before rendering, as a video waits
  for an end card that is out of date.

### Jobs

- **A job that finished is not run again** (#202): a job whose work was
  done (an upload, a paid generation) is now saved as done even when
  Bardo had briefly lost hold of it, for example while the database was
  busy or the computer slept, or when you closed Bardo just as it
  finished. Before, such a job ran a second time, which could upload or
  pay for the same thing twice. A job that was stopped part way still
  goes on from where it stopped, and a job the background agent took
  over stays the agent's.

### Projects

- **A new folder for a project whose folder is gone for good** (#348):
  when a project's folder cannot be found, the switcher and Overview now
  offer **Make a new folder here…** beside **Locate…**. It asks where,
  and gives the project a new, empty folder there: its jobs start again,
  and what its videos kept in the old folder is made again when you ask.
  If the old folder comes back later, **Locate…** still takes it.
- **A drive unplugged during a job loses nothing** (#348): a scene job
  that finds a portrait missing because the project's folder went away
  while it ran now keeps the portrait, fails no scene and pays for
  nothing. The job waits on Jobs and goes on by itself once the folder
  is back.
- **A slow network folder never freezes Bardo** (#348): project folders
  are read in the background, each given three seconds at most, and a
  folder that does not answer counts as not found. Opening the switcher
  or typing a new project's name no longer reads the disk on the
  window's thread.
- **Jobs follow a moved channel** (#348): a job retried after its
  channel moved to another project waits for that project's folder, not
  the old one's. A channel moved while media is being moved gets its own
  move, queued right behind.

### Who does the AI work

- **Your ChatGPT plan can pay for OpenAI's text** (#590): the route
  built in 0.7.0 is now on. In Settings › API keys, under **Plans you
  sign in to**, the **ChatGPT plan** card signs in with OpenAI's own
  **Sign in with ChatGPT** in your browser, and **OpenAI route** picks
  whether OpenAI's text is paid by your OpenAI key (the default) or by
  your plan, with the same two switches as the Claude route, both off.
  OpenAI now opens plan usage to personal projects that run locally, as
  Bardo does. Pictures and research by OpenAI stay on the key. The guide
  page *Use your ChatGPT plan* and the Settings tour cover it. The
  privacy policy (version 23) says what the sign-in and its checks send
  OpenAI; Bardo asks you to accept it again before using YouTube.
- **The plan's model list is read as OpenAI documents it** (#590): the
  card's check keeps the models OpenAI lists for display, so a real plan
  no longer fails it for an answer in the documented shape.

### Privacy

- **The privacy policy is at version 23**: it now says what the ChatGPT
  plan's sign-in and its checks send OpenAI (#590). After updating,
  accept it again in Settings › About before Bardo uses YouTube; until
  then, scheduled YouTube uploads that Bardo publishes itself stop and ask
  for it, and YouTube metrics are not read. Videos already scheduled on
  YouTube itself publish as planned.

### Upgrading from 0.8.0

The database updates itself on the first start; projects, styles, keys,
products and connections carry over. OpenAI's text stays on your key
until you sign in to a ChatGPT plan and pick it as the route. Accept the
privacy policy again in Settings › About before Bardo uses YouTube.

## 0.8.0

### Research

- **Leads from Firecrawl's free indexes before each research pass**
  (#672): save a Firecrawl key in Settings › API keys (the free plan is
  enough, and **Test key** is one free lookup that sends nothing of
  yours) and a dossier's research looks each pass's focus up in two
  indexes of primary sources first: research papers and US government
  publications. Each index gives a pass up to five leads, quoted as
  material the pass may open, cite or ignore; only a lead the pass's
  notes cite counts among the pages the run read, and every entry still
  waits for you. Settings › Dossier has a switch per index, both on once
  the key is saved. The lookups are free and never appear in Costs, a
  lookup that fails never fails the run, and each run on the Research tab
  says what every pass looked up and how many leads it got. A lookup
  sends Firecrawl one line: your instruction or the dossier's question,
  with the video's title and angle (privacy policy, version 22). Without
  a Firecrawl key nothing changes.
- **What a lead is** (#671): the indexes are Firecrawl's Research Index
  of papers and its Government Index of US statutes, regulations, court
  opinions and agencies' publications, reached with your own Firecrawl
  key. The lookups use no Firecrawl credits on any plan; only papers the
  index scores as plausible, and only `https` pages, are kept, and a PDF
  is kept as a lead without its address.

### Privacy

- **The privacy policy is at version 22**: it now says what goes to
  Firecrawl when a dossier's research looks a pass up in its indexes. After
  updating, accept it again in Settings › About before Bardo uses YouTube;
  until then, scheduled YouTube uploads that Bardo publishes itself stop
  and ask for it, and YouTube metrics are not read. Videos already
  scheduled on YouTube itself publish as planned.

### Upgrading from 0.7.0

The database updates itself on the first start; projects, styles, keys and
connections carry over. Research works as before until you save a
Firecrawl key. Accept the privacy policy again in Settings › About before
Bardo uses YouTube.

## 0.7.0

### Who does the AI work

- **OpenAI or Gemini can write the text** (#570): **Text**, under *Who
  does the AI work* in Settings › API keys, picks who writes every text
  task (ideas, scripts, scene plans, prompts, titles, the scene chat and
  Ask Bardo): Claude (the default), OpenAI on your OpenAI key, or Gemini.
  **Main model** picks the model OpenAI or Gemini writes with.
  **Research on the web** picks who researches dossiers and products:
  Claude (the default) or OpenAI with its web search. A provider whose key
  is not saved can't be picked and says which key it needs. The OpenAI key
  has its card, step-by-step setup and check in Settings › API keys.
  Estimates, budgets and Costs name the provider and model that answered.
  A job running when the choice changes fails at its next request with
  nothing sent, so no job is split between two providers. Bardo never
  sends a failed request to another provider by itself.
- **Your Google AI plan for Gemini's text** (#577, #578): **Google AI
  plan**, under *Plans you sign in to*, finds and checks your own
  installed, signed-in Antigravity command line, after you read and tick
  what Google's terms say. While Gemini writes, **Google route** then
  picks the Gemini key (the default) or the plan, and **When a route
  can't pay** says whether a request the plan refuses moves to the key.
  The plan runs with every tool denied; pictures and a model the plan
  does not list always go to the key, priced first.
- **Narration by Google voices** (#575): *Choose a voice* on a narrator
  lists Gemini's thirty ready-made voices beside your ElevenLabs ones,
  grouped by provider. A Google voice is read by Gemini 3.8 Flash TTS on
  your Gemini key and heard back by Gemini Transcribe to time its words
  for the captions; both calls are priced and recorded in Costs. Cloned
  voices, voice changing, cleaning and timing a recording stay with
  ElevenLabs.
- **Video analysis by OpenAI** (#588): **Video analysis** picks who
  analyses the video files a learned style is learned from: Google (the
  default) or OpenAI. With OpenAI the file never leaves this computer: the
  model asks Bardo for frames, a cropped part or a stretch of sound, a few
  turns at most within a budget Bardo holds, then answers. The estimate is
  the most those turns can cost (about US$ 5 for a 10-minute excerpt);
  **Retry** goes on from the last answered turn. YouTube links are always
  analysed by Google.
- The failure for used-up OpenAI credits no longer offers a plan route
  this version does not have (#613).

### Music and transcription

- **Music by Lyria** (#574): beside **Generate music**, pick who composes,
  each with what a track costs: ElevenLabs Music (the default) or Google's
  Lyria on your Gemini key, at US$ 0.08 a track. Lyria makes songs of up
  to about three minutes, so it is offered for narrations of three
  minutes or less, and shown greyed out with that reason above. A Lyria
  track that comes back shorter than the video or that may sing is kept
  for review with a mark (it is already paid for); one that may sing can
  be used only after you play it. A track longer than the cut ends with
  the cut, fading out.
- **Choose who transcribes** (#574): **Transcription**, under *Who does
  the AI work* in Settings › API keys, picks who writes down what a
  capture says to check it follows the script: ElevenLabs (the default)
  or Google's Gemini Transcribe on your Gemini key. The capture's voice
  stays with ElevenLabs. The privacy policy says what goes
  to Google for each.

### Appearance

- **Amounts in the text's face** (#644): Bancada draws prices, times and
  counts in Geist with figures of one width, where it used Geist Mono, so
  *US$ 47,25* no longer has a gap each side of its comma and a line like
  *about US$ 0,01* keeps one face; columns of figures still line up. A
  high contrast theme draws its figures in the Windows font, as its text.
  Only the terminal themes, monospace throughout, keep a monospace face.
- **The video list holds its titles** (#640): in Bancada the table's
  *Video* column takes the room the other two leave, so a title shows
  whole (on two lines where one does not hold it) and the line under it
  drops the format to a word (*Short*) before it would be cut; the
  *Next step* column says the step alone. A posted video shows no line of
  stages: it says *Posted* and the day its first post went up. In Palco
  the cards of a row share its width (three in a window 1000 px wide),
  and a video with no picture yet shows its shape in the project's color
  with the first letter of its title.
- **Figures in a grid** (#641): the summary figures of the *Render* and
  *Publish* stages and of *Performance* (and of Costs) stand two by two
  beside a list and four across where the screen is wide, where they were
  piled one per row; the stage's actions show without scrolling in a
  window 1000 × 700. A figure said in words (*On*, *By Claude*) is set at
  a card title's size, not a number's, and a number steps down a size
  where its card does not hold it whole (Palco's figures are the largest).
  In Caderno's narrow video rows, *Open* and *Continue* drawn as an icon
  show an arrow, no longer a plus (#652).
- **Templates as a list** (#642): the kinds of template are a list, one
  row per kind, under two headings, *For videos* and *For ads*, and the
  kind shown is the selected row, where they were a cloud of buttons whose
  selected one looked disabled. The versions are listed under the
  template's name, and *Import from another project* and *Open item
  file…* wait in its **⋯** menu. *Make it this project's own* drops its
  icon where the detail is narrow.
- **Set budget in a narrow window** (#653): on Costs › Budgets, a
  provider with no budget gives *Set budget* the room it has: the words
  go first, then the button becomes a **+**; it is no longer drawn over
  the *Spent* column.
- **Words and dotted lines stay whole** (#638): a line of facts joined by
  *·* wraps between items, never inside one, and never starts or ends
  with the dot; network names keep whole words, and the title bar's
  channel count shows whole or not at all.
- **Rows stay inside their cards** (#636): on Costs (unpriced calls,
  Budgets), Accounts, Videos, Products, Research and Jobs, rows that ran
  past their card now wrap or give way; Budgets' columns are measured
  from their cells and the state chip sits under the usage bar.
- **A toolbar's main action is never cut** (#637): once its other
  actions are icons, a toolbar that still does not fit takes a second
  line; in Palco the toolbar takes a line of its own under the stage
  strip.
- **Headers and the stage strip** (#639, #660): the stage you are on
  keeps its name in the strip; stage names show whole or only the current
  one, never cut short; in a video's header the facts leave before the
  title shortens, and in the narrowest window the way back is its arrow.
- **Small alignments** (#643, #659, #661, #662): the hints under *Who
  does the AI work* are one or two lines with *More in the guide*; the
  interface style cards share their row; summary figures keep two columns
  down to 640 px; Caderno's video state line flows by whole items and the
  reading view's rows are inset like the open scene; an account's preset
  chip takes its own line at 640 px; the narration's words lose a double
  gap; the Voice heading on Narrators is no longer repeated.
- **Performance says *all synced*** (#658) when every post is synced,
  where it read the count twice (*4 4 synced*).

### Pictures

- **Choose the picture model** (#573): **Picture model**, under *Who does
  the AI work* in Settings › API keys, picks the model that draws every
  picture: Nano Banana 2 (the default), Nano Banana 3 or Pro on your
  Gemini key, or OpenAI's GPT Image at standard or fine quality on your
  OpenAI key. The menu shows what a picture costs with each one; a model
  whose key is not saved says which key it needs. A channel can pick its
  own, beside its video model. A picture job never changes model by
  itself, and Costs and each picture's details name the model that drew
  it.

### Clips

- **A 480p draft first** (#604): a channel's **Scene clips** can make
  each scene's clip as a cheap 480p draft on models with a draft tier
  (Seedance 2.0 and 2.5 on the Higgsfield plan). The draft plays in the
  cut marked **Draft**; **Make the final**, priced on the button, finishes
  it at 1080p (Seedance 2.5, within seven days) or upscales its own frames
  (Seedance 2.0), never generating the clip again. **Full resolution
  instead** makes a new full clip. Costs lists drafts and finals apart. A
  draft can't be edited with AI until its final is made (#633).
- **The clip sees the scene's references** (#605): the pictures a
  scene's image was drawn with (the cast's portraits, the product, the
  place and recurring objects) go with its clip on models that take
  reference pictures, each with its job in the prompt; **References**
  beside the clip lists what went and what was left out. New on the
  Higgsfield plan: **Seedance 2.0 Mini** and **Happy Wan**.
- **The scene's camera** (#605): **Camera**, under a scene's Motion, says
  how it is shot (**Position**, **Lens**, **Move**, **The viewer
  learns**). The scene plan fills it and every clip prompt carries it.
- **Control videos ModelArk can't read** (#223): a capture's control
  video outside what Seedance 2.5 on BytePlus ModelArk reads (frame rate,
  sides, pixels, shape) is refused with the reason before anything is
  staged or paid.

### Motion guides

- **A motion guide for a scene** (#608, #622, #623, #625): on the Clips
  stage, **Make a motion guide** has the text model write a short grey
  animation of simple shapes that shows the video model the clip's
  camera, lens, framing and timing. Bardo draws it on this computer, for
  free, shows its contact sheet and what drew it; the text model checks
  the sheet once. **Approve guide** sends it with the scene's clips as
  their first reference video, on models that take reference videos
  (Seedance 2.0, 2.0 Mini, 2.5 and Happy Wan on the Higgsfield plan).
  Writing and checking cost what two text requests cost.
- **Settings › Motion guides** (#624): turn each renderer on or off (the
  Rust port, on the graphics card or the processor; the C++ engine,
  1920 × 1080 only) and pick the default, or **Ask each time**. A
  renderer missing from this copy says so and is never replaced by
  another.

### Privacy

- **The privacy policy is at version 21**: it now says what goes to
  OpenAI when it writes, researches or analyses video files (frames and
  sound it asks for, never the file), to Google for Gemini's text, its
  voices, transcription and Lyria music, and what your Google AI plan's
  command line receives. After updating, accept it again in Settings ›
  About before Bardo uses YouTube; until then, scheduled YouTube uploads
  that Bardo publishes itself stop and ask for it, and YouTube metrics are
  not read. Videos already scheduled on YouTube itself publish as planned.

### Under the hood

- Bardo builds on stable Rust again, with ONNX Runtime 1.31 for the local
  vision models (#257).

### Upgrading from 0.6.0

The database updates itself on the first start; projects, styles, keys and
connections carry over. Nothing changes until you pick another provider:
Claude still writes, ElevenLabs still narrates and transcribes, Google
still analyses video files, and clips are made at full resolution. Accept
the privacy policy again in Settings › About before Bardo uses YouTube.

## 0.6.0

### Search

- **Search or go to, on Ctrl+K** (#407): a field in the middle of the
  title bar, on every screen and over the editor, reaches Bardo from the
  keyboard. Type a few letters to go to any screen, Settings tab, Global
  library tab or stage of the open video, to open a video or another
  project, to pick an interface style, mode, theme, accent or density, or
  to run an action of the screen you are on (its header's, its **⋯**
  menu's and its toolbar's). Capitals and accents do not matter. An
  action picked there presses its own button, so whatever costs money or
  needs a confirmation still asks first; what cannot run now is listed
  with the reason. What you type also offers **Ask Bardo** with the
  question typed and not sent, and the guide's best sections. The welcome
  tour gains a step for it.

### Appearance

- **The last pass over the interface styles** (#409): the outlines of the
  Black Gold and Brass themes are a little stronger, so every panel and
  card stands out from what is under it; under a terminal or high
  contrast theme the Appearance panel's note on the accent wraps instead
  of running out of the panel; and the Guide's Settings page shows a
  video's scenes in each interface style.
- **Interface size: 90, 100, 110 or 125%** (#408): Settings › Appearance
  gains **Interface size**, under Density. Text and spacing grow or
  shrink together, with rows, fields, buttons, the sidebar and the
  miniatures in lists; pictures shown for review and the editor keep
  their size, and no text is drawn under 11 px. A screen is arranged by
  the room the window has at your size, and in a window too small for a
  size above 100% Bardo shows the largest that fits and returns to yours
  when the window grows. **Search or go to** offers each size, and the
  settings file carries the choice. Fixed on the way: in a small window
  the rows of a long list (the networks of Render and Publish) no longer
  draw over one another.
- **Caderno, a third interface style, and the reading view of scenes**
  (#406): Settings › Appearance and the Appearance button offer
  **Caderno** beside Bancada and Palco. It reads like a document: no
  panels and no cards, thin rules and white space, text in Instrument
  Sans. The navigation is a column of names with no icons, and folds into
  a menu button in a narrow window; a page's text keeps to a column 680 px
  wide, while tables such as Costs take the room there is; the Overview
  and Videos show each video as text beside its picture. The Scenes and
  Clips stages gain a third view, **Reading**, in every interface style
  and Caderno's own: one row per scene with its time, its narration over
  its prompt and a small picture, and the scene you pick opens where it
  is, holding everything the details hold beside the table and the
  gallery (the pictures and their buttons, the prompt, the place, the
  clip, Adjust with AI, the generation details). In the narrowest window
  reading gives way to the table. Under a terminal theme the navigation
  and the open scene are outlined; under a high contrast theme an outline
  stands in place of the open scene's lighter ground.
- **Palco, a second interface style** (#405): Settings › Appearance and
  the Appearance button offer **Palco** beside Bancada. It puts the
  picture in front, in the open project's color: the navigation, a list
  and the details are cards that float over a ground lightly tinted with
  the accent, buttons are round, text is in Barlow with condensed titles,
  a stage's actions sit at the end of the row of stages, a video's scenes
  show as a gallery, and the Overview and Videos show a card per video
  with its picture. With the **Automatic** accent Palco follows the open
  project's color. Every screen does the same things as in Bancada, and
  switching keeps the screen, the selection and what you were typing.
  The terminal and high contrast themes keep their own font, corners and
  outlines in Palco.
- **Appearance choices and the Appearance button** (#404): Settings ›
  Appearance gains the **Mode** (Light, Dark, or Windows) with one theme
  for each, picked from cards; the **Accent** (the theme's own, the open
  project's color, or one of eight colors, each drawn for the theme it
  shows in); the **Density** (compact, comfortable, spacious); how the
  **Sidebar** shows (by the window's room, always whole, always
  collapsed); and the **Start screen** (the Overview or the last video
  open). The **Appearance** button in the title bar, on every screen and
  over the editor, opens a panel with the interface style, the mode, the
  theme, the accent and the density: each applies at once and the panel
  stays open. Every choice is saved to the profile and travels in the
  settings file; a profile or a file from before keeps its theme. The
  tab's groups are now **Theme**, **Room on screen**, **As you work** and
  **Language and help**.
- **Interface styles take the layouts' place** (#395): Settings › Appearance
  has **Interface style** where the layout was, with **Bancada** as the
  first style. The Workspace and Studio layouts are gone: a profile on either
  opens in Bancada with its theme. The jobs line Studio's status bar showed
  is in the title bar (#398).
- **Bancada in Geist, with surfaces that read apart** (#396): the base themes
  are colors only and take their font and corners from the interface style,
  so Bancada draws in **Geist** (figures in Geist Mono), both shipped with
  the app, in two weights. Each base theme has four surface levels (ground,
  panel, raised, overlay) that differ, and floating panels cast a shadow.
  The terminal and high contrast themes keep their own font, corners and
  flat surfaces.
- **Scenes as a table or a gallery** (#395): the Scenes and Clips stages
  show a video's scenes as a **table** (Studio's, with its columns and keys)
  or a **gallery** of cards, chosen above the scenes or in Settings ›
  Appearance under **Scenes view**; the inspector stays beside both. A
  profile that was on Studio starts on the table. A narrow table gives up
  columns from the right and shows each scene's state instead; the inspector
  keeps what gave way.
- **One primary action on each screen** (#397): the accent color fills a
  single button per screen, the one that moves the work on (a dialog's
  action, the picked item's pending decision, the stage's next step, or the
  screen's create action). Every other button is an ordinary or a quiet one,
  with the same height and text on every screen.
- **Overview features the video you opened last** (#397), with its next step
  as the screen's primary action, its cost beside the button and **Open
  video**; the other videos in progress are listed under **Also in
  progress** with quiet actions.
- **States, facts and choices read apart** (#397): a state is a chip with a
  tone and an icon; a name, a format, a price or a score is plain text with
  its label; a choice between a few options is a segmented control with the
  chosen one raised. A warning keeps the warning tone and *new* / *to review*
  the info tone, so neither shares the selection's color.
- **A compact sidebar that counts** (#398): Bancada's sidebar is narrower,
  with rows at the density's height. **Ideas** counts the ideas waiting for
  you and **Videos** the videos in progress, the same the Overview lists;
  **Costs** shows the month's amount, with a mark before it when a budget
  is nearly spent or reached and the budgets in its tooltip. No name wraps
  or is cut: a theme with a wide font widens the sidebar instead.
- **The jobs line is in the title bar** (#398), at the right before the
  window buttons: what is running, in a few words, and a click opens the
  Jobs panel. In a window under 960 px wide it is in the tooltip of the
  **Jobs** icon.
- **Narrower windows give way in steps** (#398): under 1200 px the summary
  beside a screen goes under it and the details beside a list narrow; under
  960 px the sidebar is a rail of icons and the details lie over the right
  side of the list, shown when you pick an item and put away with **Close
  the details** or Esc (**Show the details** brings them back).
- **A one-line header on every screen** (#399): where you are, the title and
  the screen's facts on one line, then the help button, a **⋯** menu and the
  screen's main action. Nothing wraps: a narrow window shortens the title,
  then keeps the last facts behind **+N**. A video's settings summary is now
  its facts (a click on one, or the pencil, opens the settings), the arrow
  that collapsed the summary is gone, and **Show archived** and **Move to a
  project…** are in the **⋯** menu.
- **One help button per screen** (#399): the **?** in the header opens the
  menu the Guide entry used to open, starting with what the screen is for,
  then its tours, the user guide, Ask Bardo and the shortcuts. It reads
  **Tour this screen** while that tour is new. The sidebar's **Guide** opens
  the guide itself, and the tours setting is named **Hints**.
- **Tabs and stages on one row** (#399): Settings, the Global library and a
  learned style show their tabs on a single row, with the ones a narrow
  window has no room for in a **⋯** at its end. A video's stages are a
  strip of one row: each stage has a mark for its state (done, generating,
  needs you, partly made, open, locked, optional), so the state never rests
  on color, and stages far from the open one give up their text first.
- **Every video shows its picture** (#400): the Overview and Videos list
  each video with a **miniature**, a small copy of the picture of its first
  scene, never cut to fit; a video with no picture yet shows an empty slot in
  its shape. The Overview's **Resume** features the video you opened last
  with its stages on a line, and **Also in progress** is a table. **Videos
  starts on the list** of the project's videos, with each one's stages and
  next step; **Videos** before an open video's name, or in the sidebar, brings
  the list back. The small copies are kept apart from your work, outside
  backups and project packages.
- **Scenes you can read at a glance** (#401): on the Scenes and Clips stages
  the **table** shows each scene's picture in the video's shape, its
  narration over its prompt, its time and its state, with the image, clip,
  model and cost as columns while the window has room; the **gallery** shows
  one picture per scene with its number, time and narration under it, and
  gives way to the table in the narrowest window. Bancada starts on the
  table. One bar holds the filter, the view and the stage's actions with
  their estimate; what the stage has to say is one line with its action; and
  **Who appears** rests as one line until you press **Edit**. The picked
  scene opens in sections: picture, narration, prompt, place, people and
  **Adjust with AI**, with **Open in Clips** or **Open in Scenes** to the
  other stage. A scene to review carries a dot and its word everywhere.
- **Forms in groups** (#402): Narrators, World, Products, Channels and a
  network account show their fields in named groups, two columns wide when
  the window has room. What you do with the item itself (import, duplicate,
  export, archive, delete, move, share) is in the **⋯** menu beside its
  title, and **Save** stays in sight at the foot of the form, lit while
  there is something to save. Most info marks became hints that show under
  a field while you are in it; the marks stay where a choice costs money or
  follows a network's rule. World's list shows each item's picture.
- **Every screen on the same scales** (#403): Ideas, Templates, Performance,
  Costs, Jobs, Settings, the Guide, Styles, the dossier and every stage of a
  video now take their text sizes, spacing and controls from the interface
  style, as the rest of the app already did. The Jobs panel lists jobs as
  rows across the panel, with the percent in its own column. On Ideas and
  Templates the info marks beside a field became hints under it, and the
  ones beside a title moved to the help button's menu; the marks stay where
  a click costs money.
- **Settings as forms in groups** (#551): every Settings tab lists its
  settings as fields in named groups, two columns when the window has the
  room. A provider's key, a plan and a media bank are fields with
  their state beside the name, and a network's app is a group, where each
  was a card, so more of them fit on screen. What an info mark beside a
  field said is under the field, with **More in the guide**; a field you
  type in or pick from shows it while you are in it. What a mark beside a
  title said is in the help button's menu. The marks where a choice sets
  what a later click costs stay. A change that could not be saved says
  why in a notice over its field.
- **Styles as forms in groups** (#554): a learned style lists its name,
  render line, sections, names kept out and suggested settings as one
  form in groups, two columns when the window has the room, and **Save**
  stays at the foot. **Delete**, **Bring into the project**, the sharing
  actions and both imports are in the style's **⋯** menu, beside its name;
  a new style offers its two ways one under the other. What an info mark
  beside a field said is under the field while you are in it, with **More
  in the guide**; what a mark beside a title said is in the help button's
  menu while that part is on screen. The mark beside **Write again** stays,
  because that click costs money.
- **Fewer info marks on Performance and the dossier** (#555): what a
  figure of a post means (engaged views, reach, interactions, RPM, CPM, a
  number that reads **Hidden** or **—**, the retention curve and its drops)
  and what a sync reads are in the help button's menu while they are on
  screen, on Performance and on a video's Publish stage. What a post's
  state means, and why a post reads **Not found**, shows in a line under
  the state. The dossier says what its parts are for in the same menu, for
  the tab on screen; the name of an entry and the basis of a declared
  import keep their line under the field, with **More in the guide**. The
  marks beside the research, the story bible and **Review the candidates**
  stay, because those clicks cost money. The help menu scrolls its
  sentences when a screen has many, and the list of a dossier's runs has a
  sentence of its own, where its mark only repeated the title.
- **Fewer info marks on a video's stages** (#558): on Brief, Script,
  Narration, Capture, Render and Publish, what a part of the stage is for
  (the brief and its claims, versions in other languages, the player's
  words, a take's mode, analysis, control video, set and preflight checks,
  what a render makes, the chapters, the thumbnail, the credits, the post,
  an ad's review and its export for ads) is a sentence of the help button's
  menu while that part is on screen. What **Out of date** means beside a
  narration, a render or an export, what **Use this track** and **Also show
  in Feed** do and what **As posted** adds show in a line under them; what
  to type as a Reel's cover, an ad's brand accounts or the end card's
  second line shows while you are in the field, and so does what explains
  the narrator, format, length and visual style in a video's settings. An
  info mark stays where a click costs money, where it cannot be undone
  (accepting a new script, removing a capture, an upload) and where a
  network's rule applies (**Made for kids**, sending a thumbnail, the
  synthetic-content label, the commercial disclosure).
- **Keyboard focus has its own ring** (#397), apart from the selection: a
  chosen row in a list, the scenes table or the gallery shows a ring in the
  theme's focus color while the keyboard drives it. Under high contrast what
  is chosen also carries a check.
- A settings file carries the interface style and the scenes view. A file
  from an earlier version imports as before and changes neither.

### Scenes

- **Composed scenes by hand** (#473): a scene can show a title, a key
  number, a comparison of bars, a ranked list, a timeline or a quotation
  that Bardo draws itself, in the channel's graphics, for free and without
  sending anything to a model. Pick **Composed** beside **Drawn** and
  **Found media** (in an ad, among the scene's kinds), fill in the design's
  form and **Save**; each element enters on the word of the narration you
  click, and a value can name its dossier entry. The preview shows the
  scene with every element in place as you type, **Play** opens its clip,
  and **Compose now** makes the clips that wait. Turning a scene composed
  and back keeps its drawing and its composition. Bardo's own check of the
  numbers, dates and quotations against the dossier flags them on the form,
  on the stage and as a warning in the render review. A version in another
  language marks its composed scenes **Text in the source language** and
  **Check the cues** until their forms are saved again. The editor says
  when a cut leaves a composed scene while an element still moves.
- **Objects that come back look the same** (#361): when the scene plan
  shows an object in more than one scene (a cup, a car, a letter), it gets
  a fixed description and a reference picture drawn once, before the first
  scene that shows it, and every scene with it is drawn from that picture.
  An object picked from the World is shown instead of being drawn again.
- **Adjust a scene by chatting with AI** (#368, #369, #370, #380): a scene
  opens a chat where you say in words what to change. Claude offers the
  options, each with its price: a new image from the current one, a new
  clip, the image edited and then a new clip, or, with a Gemini key, the
  clip itself edited by Gemini Omni (for 3 to 15 second clips), which keeps
  its motion and timing. Nothing paid runs before you confirm, and a new
  image waits for review. The chat sits beside the scene, at the bottom of
  the window or floating, as you choose.
- **A bridge clip over an abrupt cut** (#363): in the editor, select the
  clip after a cut and ask a video model that ends on a given frame for a
  short clip from the last frame before the cut to the first after it. The
  bridge covers half its length on each side and never adds time; preview
  it in place, then **Use** lays it over the cut in one undoable edit, or
  **Discard** drops it.

### Learned styles

- **Styles, a new place** (#382): after World in a project, and as a tab of
  the Global library. It browses the catalog of visual styles and holds
  **learned styles**: a name, a render line and six sections (Script,
  Narration, Pacing, Visual, Music, Themes) that say how a kind of video is
  made. Styles are shared like every library item.
- **Learn a style from videos** (#384, #385, #386, #461): a new style
  starts on two ways in, learn from videos or write by hand. Add up to
  eight reference videos, as files of your own or links to public YouTube
  videos, with the part to watch; Google's Gemini analyses each one and
  Claude writes the style from the analyses. What it writes waits beside
  each section for you to accept, edit or drop. The style opens under three
  tabs (Text, Reference videos, Use and sharing), with **Save** pinned at
  the foot of Text and on only while something changed.
- **Add videos later and write again** (#388): a new reference video is
  analysed alone and the style is written again from every analysis; each
  waiting text shows what it changes, sentence by sentence. **Write again**
  rewrites from the analyses the style already holds.
- **Boards** (#389): adding a reference video can make a board, up to 12
  stills of a file at the analysis's moments, or links to those moments of
  a YouTube video. Stills stay on your computer.
- **Use a style on a channel or a video** (#383, #387, #390): a channel can
  hold a default learned style, and a video follows it, holds its own or
  has none. The sections you switch on reach the script, the scene plan and
  the music prompt; with **Visual** on, every scene picture, portrait and
  thumbnail background is drawn in the style's learned look. A style's
  suggested settings (format, captions, spoken word, transition and motion
  on stills, each with what the analyses saw) can be applied to a channel
  or to one video, which then keeps settings of its own.
- **Themes in the line of a style** (#391): **Suggest in the line of a
  style** on Themes has Claude propose ideas in the territory of a learned
  style's Themes section, never retelling its reference videos' subjects.
  Each idea shows the style's name. A plain **Suggest themes** sends what
  it always sent.

### Topic dossier

- **A dossier for each video** (#435): a new, optional first stage for
  narrated and loose videos holds what the video may say, marked as real
  facts, myths and legends, or fiction. Entries are typed, edited, confirmed
  or rejected by hand; the confirmed ones reach the script and the image
  prompts, and no prompt to a model that draws or animates is sent while it
  names one of the dossier's real people.
- **Research in passes** (#436): **Research** has Claude search the web
  for the topic in passes (overview, legends, open questions) and write
  entries from the sources it read, which wait for you. Depth is Quick,
  Full or Exhaustive, set in the new Settings › Dossier tab and per run,
  with its ceiling and usual cost before you start.
- **Story bible** (#437): for a video with fiction, Claude writes its
  characters, places, events and rules, built on the facts you confirmed.
  A confirmed fictional person or place can be saved to the World.
- **Script checked against the dossier** (#438): each statement of the
  script is tied to the entry that backs it, and unbacked statements or
  myths told as fact are flagged on the Script stage. Nothing is locked.
- **Found media** (#439, #440, #441, #460): the Media tab searches open
  media banks (Wikimedia Commons, Openverse, NASA, and Pexels and Pixabay
  with your key) for the video's terms, and lists candidates with their
  source and licence. **Review the candidates** has a model with vision
  rank them by fit and warn about watermarks and logos; you approve or
  reject each. Footage you bring yourself is declared with its licence.
- **Custom media banks** (#443): add a bank of your own from a YAML or JSON
  description file in Settings › Media banks, tested before it is used.
- **Found scenes in the plan** (#444): a scene can show an approved picture
  or clip as it is, planned by Claude or picked on the Scenes stage. Found
  scenes are never drawn or paid for. The render, upload and export reviews
  show how much of the video is reused media.
- **Attribution in every post** (#442): the credits a licence asks for go
  into each network's description, and on screen when it asks for that;
  **Check the pages again** on Publish reads the sources' licences once
  more before you post.
- **A finish for the whole cut** (#445): None, Neutral, Documentary, Aged,
  Cinematic or Vivid grades drawn and found clips alike, as a channel
  default or for one cut, with **Keep as it is** per clip.
- **Follow-on clips** (#446): a drawn scene's clip can start from the last
  frame of the scene before, and end on its own image with a model that
  ends on a frame. Off unless you turn it on.

### Claude on your own plan

- **Claude text on your Claude plan** (#547, #548): Settings › API keys
  gains a **Claude plan** card that finds the Claude Code installed on your
  computer and checks that it is signed in to your Claude subscription, not
  to an API key. **Claude route** then chooses where Bardo's Claude text
  goes: the API key, as before, or your plan. Runs on the plan show in
  Costs at no charge, beside what they would have cost on the API.
- **Plan limits and switches** (#549): a refused request says why (rate
  limit, credits used up, or the plan's limit with its reset time), and the
  plan's limits show on the card, in Costs and in the jobs panel. Two
  switches, both off by default, move a refused job to the other route;
  moving to the key asks the price and budget question first.
- **Research stays on the API key** (#550): research on the web, such as
  the dossier's, always uses the Claude API key, because on the plan it
  could be held neither to its sources nor to its limits. The card says
  so.

### Working on a video

- **More room for a video's work** (#366): the video's settings are one
  line of chips (narrator, format, length, visual style, mode and what the
  video costs against its cap) with **Edit**, which opens every setting in
  a popup. The line can be folded. Show folder, Archive and Delete are in
  the **⋯** menu.
- **One cost line per action** (#462): each paid button has one cost line
  (the usual cost, then the ceiling), and a month's budget from 80% on is
  named once per screen instead of under every button.
- **Library forms with no project open** (#411, #464): Products, Narrators
  and Styles save to the global library from the form's main button, with a
  notice at the top, instead of a save button that stayed off with no
  reason.

### Guide

- **Ask Bardo** (#422): the Guide's field also takes a question in your own
  words. The **Ask Bardo** row above the results shows the model and the most
  the question can cost; Ctrl+Enter, a click, or the arrows onto it and Enter
  ask (Enter alone never does). The answer opens as a page with numbered
  steps whose **Show me** lights the place, the guide sections it came from,
  what it cost, **Copy**, **Delete** and a follow-up field. **Your questions**
  lists the saved conversations. **Ctrl+F1** and **Ask Bardo…** in the Guide
  menu open it; Settings › Appearance chooses the model.
- **The Ask panel over any screen** (#423): **Ask Bardo** in the help menu
  and **Ctrl+F1** open the same questions in a panel over the screen you
  are on. **Show me** folds it to a bar with the step's number and **Next
  step**, away from what is lit.

### Privacy

- **The privacy policy is at version 14**: it now says what Bardo sends,
  and only when you ask, for reference videos and YouTube links (to
  Google's Gemini API), ideas in the line of a style, dossier research, the
  story bible, the dossier check, the media review and found media in the
  scene plan (to Anthropic's Claude), searches of the media banks, and Ask
  Bardo questions. After updating, Bardo asks you to accept it again in
  Settings › About before it uses YouTube. Until you do, scheduled YouTube
  uploads that Bardo publishes itself (in the app or with the background
  agent) stop and ask for it, YouTube metrics are not read, and YouTube
  connections are not confirmed. Videos already scheduled on YouTube itself
  publish as planned.

### Upgrading from 0.5.1

The database updates itself on the first start; projects, styles, keys and
connections carry over. The Workspace and Studio layouts are gone: a
profile on either opens in **Bancada** with its theme, and Studio's scenes
table is the table view. Accept the privacy policy again in Settings ›
About before Bardo uses YouTube.

## 0.5.1

### Rendering

- **Render without an account** (#360): the Render stage lists every
  network. A network with no connected account gets a **File** target that
  renders a video to download, share or post by hand and never uploads, so a
  channel with no accounts can render now. Publish lists those files with
  "post it yourself or add an account".
- **This video's render settings** (#360): each target's inspector changes
  frame, resolution, codec, bitrate, length limit and loudness for this
  video only, over the account's or the network's preset, with **Save** and
  **Restore defaults**. Changing them marks the last file out of date.
  Project packages carry these settings and file renders.

### Updates

- **What's new in a popup** (#359): **See what's new** on the update banner
  opens the release notes over the current screen, with Download, install
  review and Release page. The expand button goes to Settings › About.

### Upgrading from 0.5.0

The database updates itself on the first start. Existing renders and
accounts carry over.

## 0.5.0

### Projects

Work is organized by project: one is open at a time, with its own channels,
folder, world and libraries (#332).

- **Project switcher** (#333): open, create and star projects from the title
  bar, with favorites and recents. Channels belong to a project and can move
  to another one; Jobs and Costs filter by project.
- **Navigation by project** (#334): **Overview** is the new start screen,
  with the open project's videos in progress and each one's next step, the
  ideas waiting, the channels and this month's spending. Research and Themes
  are tabs of **Ideas**; Personas is now **Narrators** and Projects is now
  **Videos**. The **Global library** holds what every project can use.
- **Project folders** (#335): each project gets a folder with `Videos` and
  `World`, under a base folder chosen in Settings › Storage (`Documents\Bardo`
  by default, or your user folder when OneDrive syncs Documents). A folder
  that cannot be found marks the project **Folder not found** with
  **Locate…**, and its jobs wait. Backups carry each project folder.
- **Archive and delete** (#336): archive a project or a video to hide it and
  keep it read-only, optionally packing its media into `Videos.zip`. Delete
  asks for the name and sends the folder to the Recycle Bin. Costs keeps
  deleted work under its name, and amounts never change.
- **World** (#337, #338): characters, places and objects that come back
  across videos, each with a reference picture per look, drawn once and
  kept. **Who appears** picks them per video, objects may belong to a
  character, and scenes are drawn with their pictures.
- **Project libraries** (#339): narrators, products and templates belong to
  a project or to the global library. **Bring into the project** copies a
  global item into the open project.
- **Sharing between projects** (#340): import another project's shareable
  item as a linked copy, which follows every change, or as an independent
  one. **Make global** moves an item to the global library, and a
  `.bardo-item` file carries one as a single file.
- **Videos with no project** (#341): **No project** in the switcher holds
  videos started from a typed idea, with settings of their own; they export
  a file per network and move into a project's channel to be published.
  Themes gains **Write my own idea**.
- **Project packages** (#342): **Export project** writes a `.bardo-project`
  package with its records, the global items it uses and its media, never
  keys, tokens, costs or unfinished jobs. **Import a project package** brings
  one in as a new project. **Open a project from a folder** relinks a moved
  project, or brings back a deleted one whose folder you restored from the
  Recycle Bin.
- **Keys and budgets per project** (#343): Settings › This project takes an
  optional key per provider for the open project, kept in Windows Credential
  Manager, with a monthly budget for what it pays. Jobs pay with the
  project's key when it has one, else the app's; Costs splits the spend by
  key.

### Creation and editing

- **Models picked in steps** (#329): the channel defaults, a scene's model
  and a take's model are picked by provider, model, version and variant.
- **Project header** (#330): video, production and spend settings sit in a
  bar under the title, compact in windows narrower than 1,000 px.

### Fixes

- The first idea card on Themes keeps its title in wide windows (#328).
- Two videos drawn at the same time pay for a shared world portrait once
  (#351).

### Upgrading from 0.4.0

Projects, keys and connections carry over, and the database updates itself on
the first start. Bardo makes a project for each channel, named after it;
channels linked by a localized version share one project, named after the
oldest. Existing narrators, products and templates join the global library,
so nothing a channel or video used changes. Media of existing videos moves
from `%LOCALAPPDATA%\Bardo\projects` into each project's folder as a job
you can follow, cancel and resume on Jobs; other jobs wait until it ends.
Keys stay app-wide until you add a project key.

## 0.4.0

### Ads for a product

Make an ad for a product from a brief and its pictures (#272).

- **Products** (#273): a library of things to advertise (digital, physical,
  a service or an idea), each with a brief, the facts you stand behind, up to
  three images and a logo.
- **Product sheet** (#274): Claude researches the product on the web (at most
  8 searches and 5 pages) or writes from your brief, and every claim it finds
  waits for you to confirm or reject it. An ad states only confirmed claims.
- **Ad angles** (#275): Claude proposes angles for a channel's audience, the
  decision engine ranks them, and approving one starts an ad project at its
  new **Brief** stage.
- **Ad script** (#276): its own template, a claims check that marks any
  sentence no confirmed claim backs, and a new 15-second length.
- **Product shots** (#278, #285): scenes of the real product are composed by
  Bardo from your photo, with layouts and plain or drawn backdrops; your photo
  never goes to a model for them.
- **Product in use** (#279): drawn with the photo as a reference, and checked
  by you against it before its clip and the render.
- **Concept image** (#280): an idea with no photo gets a drawn concept image,
  marked **Concept** wherever it shows.
- **End card** (#281): call to action, link, offer and logo composed from a
  design per project.
- **Commercial disclosure** (#282): each post says whether the product is your
  brand or a paid partnership, as each network documents it, and the upload
  review lists every sensitive claim and unchecked text to acknowledge first.
- **Exports for ad managers** (#283): the cut in 4:5 and 1:1 besides the
  video's own shape, with ad texts of 125 and 40 characters.

### Scenes and clips

- **Storyboard** (#258): the scene plan tells one story with recurring places,
  and each image is drawn from the ones before it, so scenes follow on.
- **Visual styles** (#259): 26 styles, a default per channel and an optional
  one per video, added by Bardo to every image, portrait and thumbnail.
- **No scene without its portraits** (#269): a scene whose person has no
  portrait in the video's style is not drawn and costs nothing.
- **Shorter clips** (#260): a scene a little longer than a clip length gets the
  shorter clip, slowed to fit, up to the channel's stretch limit.
- **Google clips** (#298): Veo was shut down in the Gemini API; Google clips
  are Gemini Omni 1.2 Flash at 720p or 1080p, and a retired model is replaced
  by the one of the same resolution.
- **Higgsfield plan** (#255): spend your higgsfield.ai plan credits on clips by
  signing in under Settings › API keys › Plans you sign in to.
- **Video length** (#253): 30 seconds, 1 minute or 3 minutes per video.
- **Default video model** (#251): follows a provider whose key is saved.

### Spending

- **Spend cap per video** (#268): a new video starts with a cap of US$ 5
  (Short) or US$ 20 (long). A model with no known price always asks first, and
  a retry checks the cap again for what it still pays for.
- **Paid calls sent once** (#263, #264, #265, #266, #270, #271, #289, #290):
  a paid call is never sent twice, a lost answer is recorded in Costs, a
  stopping job keeps what it saved, and a retry leaves what a job delivered.
- **Long plans and stopped requests** (#267, #295, #309): long videos' scene
  plans stream, a cancelled job gives up its Claude request, and a paid answer
  is kept until it is applied.
- **Narration again** (#262): remaking the narration keeps paid scenes.

### Upgrading from 0.3.0

Projects, keys and connections carry over, and the database updates itself on
the first start. Channels keep their look under **From the channel's notes**.
A video made before this version keeps its spend cap and is offered the
default once. A channel or scene set to a Veo model uses Gemini Omni 1.2
Flash.

## 0.3.0

### Cost of a video

- **Production modes** (#248): each channel picks how much of its videos
  moves, and a project can pick its own in its header. **Economy** keeps still
  images with motion and no clips; **Animated hook** animates only the scenes
  in the first 10 seconds, with Kling 2.6 at 720p; **All animated** animates
  every scene with Kling 2.6 at 720p; **Premium** every scene with Kling 3.0
  at 1080p; **Channel model** every scene with the channel's clip model.
- **Whole-video estimate** (#248): the mode menu shows an approximate price
  for every mode, counting only what is left to make: script and plan,
  narration, pictures, portraits and clips. A mode whose clips need a key you
  have not saved says so.
- **Spend cap per video** (#248): set a cap in the project header, and a paid
  step that would take the video past it asks first, with what the rest of the
  video would cost.
- **Cheaper performed takes** (#243):
  - Kling 3.0 Motion Control straight from Kling, on the Kling key, with an
    optional draft on Kling 2.6. The control video is hosted in your BytePlus
    bucket when that key is saved, or else with Higgsfield's free upload on
    the Higgsfield key.
  - **Make final without a draft** where the final is a new take.
  - A test take: the first 5 seconds of a take at the model's cheapest tier,
    approved before any draft or final for the persona's look.
  - Preflight checks: one person, in frame, face large enough, steady motion
    and framed like the look. A take that fails one waits for **Send anyway**.
  - A cap on what a video's takes cost (US$ 10 unless you change it), with
    what they cost so far and what they still need on the Capture stage.

### Scenes and clips

- **Recurring people** (#246): the scene plan names the people who come back
  across scenes, each with one fixed look. Bardo draws a reference portrait of
  each before their first scene and draws every scene that shows them from it,
  so they look the same throughout. In the Scenes inspector you can edit a
  person's look or draw the portrait again.
- **Planned motion** (#246): the plan gives each scene a motion prompt, and
  its clip uses it unless you wrote your own.

### Upgrading from 0.2.0

Projects, keys and connections carry over. Existing channels use the Channel
model mode, so their videos are animated as before; new channels start on
Animated hook. Scene plans made before this version have no recurring people,
and their clips keep using the image prompt until the scenes are planned
again.

## 0.2.0

### Performance capture

Record yourself reading the script, and a persona performs it (#186).

- **Persona look** (#188): draw an original character for a persona, or use a
  photo of yourself. Real, well-known people and children are refused.
- **Captures** (#189): import a recording of yourself reading the script.
  Bardo checks that it follows the script, voices it in the persona's voice or
  cleans your own, and splits it into takes of 4 to 30 seconds at sentence
  ends.
- **Take analysis** (#190): face mesh, depth and person mask run on your
  computer, on the graphics card when there is one, with no upload. The
  installer now carries these models, so it is larger.
- **Control video** (#191): each take gets a control video (your recording,
  the face covered by a mesh, or a depth figure over your room or a picture)
  that you review and approve before anything is paid.
- **Performed clips** (#192, #194): Kling 3.0 Motion Control and Seedance 2.5
  Video Edit through Higgsfield, or Seedance 2.5 straight from BytePlus
  ModelArk, with a cheap draft before the final where the model has one.
- **On the cut** (#193): a performed clip goes on the cut where its take's
  words are said, stays in sync when the cut around it changes, and can be
  covered by a scene picture for a moment.

### Creation and editing

- **Video format** (#179): each channel and project is a Short (9:16, under a
  minute) or a Long video (16:9, 8 to 10 minutes). The script, the pictures,
  the clips and the cut follow it.
- **Localized versions** (#184): make a version of a project for a channel in
  another language or country. The script is adapted sentence by sentence, the
  scenes, clips and music are reused, and the scenes are placed on the new
  narration.
- **Generated music** (#169): ElevenLabs composes an instrumental track as
  long as the narration from the music prompt; you review it before it goes on
  A2.
- **Video transitions** (#167): ten kinds between clips, with a default per
  channel.
- **Motion on stills** (#180): Ken Burns zooms and pans on scene pictures,
  per still or varied across the cut.
- **Spoken word in captions** (#181): the word being said lights up in the
  caption.
- **Kling direct** (#168): scene clips straight from Kling's own API, with a
  Kling key.
- **Decision engine** (#164): Settings › API keys names the engine that ranks
  themes and scores cuts (JEV for now).

### Publishing and metrics

- **YouTube thumbnail and chapters** (#182): design a thumbnail from a scene
  picture or a drawn background, and add chapters to the description of long
  videos.
- **Retention over the cut** (#183): YouTube's audience retention drawn over
  the editor's timeline, with the steepest drops tied to their scene and
  sentence.

### Fixes

- A `.jpg` imported into the editor no longer becomes a 0.04 s video (#175).
- The editor keeps its parts whole in the narrowest window (#177).
- A job whose final save failed no longer runs a second time (#199).
- Saved keys are read back from Windows Credential Manager before they count
  as saved (#200).

### Upgrading from 0.1.1

Projects, keys and connections carry over. Channels made before this version
keep how their videos looked: Long format, no motion on stills, and captions
without the spoken word. New channels start as Shorts, with varied motion and
the spoken word in yellow.

## 0.1.1

- **Settings file** (#162): Settings › Backup › Settings file exports the
  keys, app credentials, preferences, budgets, personas and channels you tick
  into a password-protected file, and imports one after you tick what comes
  in. A new copy of Bardo offers it on its first start, and the installer can
  take a settings file on a first install.
- **A copy built from source keeps its own data** (#162): it uses its own
  `Bardo Dev` folders and background agent task, and shows **Dev** in its
  title bar.

## 0.1.0

The first release: niche research and theme ranking, scripts, personas and
narration, scenes, images and clips, the editor with captions, mix and
framing, render and export, uploads and scheduling for YouTube, Instagram
Reels, TikTok and X, metrics, the background publishing agent, backup and
restore, diagnostics and updates from GitHub.
