//! What the journeys of a highlight's cut (#1056) start from: films of
//! people who speak, with highlights cut from them. The people are drawn,
//! and like enough to a face that Bardo's own models find them, so who
//! speaks, and where a lesson's camera is, is what Bardo saw and nothing
//! written here. What they say is a tone for each word, lower for one than
//! for the other, which a wave shows as plainly as speech is heard.

use super::*;

/// The frames a second of every film here: words start on one.
const RATE: u64 = 25;
/// Samples of their sound, a second.
const SAMPLES: u64 = 48_000;

/// Who is in the picture, by speaker: 1 asks and 2 answers.
const PEOPLE: [[&[u8]; 2]; 2] = [
    [
        include_bytes!("../../../fixtures/faces/host-quiet.png"),
        include_bytes!("../../../fixtures/faces/host-speaking.png"),
    ],
    [
        include_bytes!("../../../fixtures/faces/guest-quiet.png"),
        include_bytes!("../../../fixtures/faces/guest-speaking.png"),
    ],
];

/// What the picture is while a line is said.
#[derive(Clone, Copy, PartialEq)]
enum Shot {
    Both,
    Host,
    Guest,
    /// A diagram, with nobody in it.
    Drawing,
}

/// A line of a film: who says it, its words (`~` is a second and a fifth of
/// silence), the picture, and the silence after it in milliseconds.
struct Line(u32, &'static str, Shot, u64);

/// Someone in the picture for a while.
struct Person {
    speaker: u32,
    /// Where the middle of them is across the picture, in ffmpeg's words.
    x: String,
    /// The bottom of them and how tall they are, in shares of the picture.
    bottom: f64,
    tall: f64,
    /// How much more of the shirt shows under that, in the same shares.
    chest: f64,
    seen: [f64; 2],
}

/// What is said in a film, and when.
struct Said {
    words: Vec<ReadWord>,
    lines: Vec<SourceRange>,
    shots: Vec<(f64, Shot)>,
}

/// The night shift: 85 s, of which the highlight is lines 4 to 13.
const NIGHT: [Line; 20] = [
    Line(
        1,
        "Welcome back. We are at the dish tonight.",
        Shot::Both,
        500,
    ),
    Line(
        2,
        "Mind the third step, it is older than both of us.",
        Shot::Both,
        500,
    ),
    Line(
        1,
        "You have worked here for nineteen years.",
        Shot::Both,
        500,
    ),
    Line(
        2,
        "Nineteen winters. Nobody counts the summers.",
        Shot::Both,
        600,
    ),
    Line(1, "Um, so who was in the room that night?", Shot::Both, 400),
    Line(
        2,
        "Two of us and a damn cold coffee machine.",
        Shot::Both,
        1_600,
    ),
    Line(1, "And what did you hear first?", Shot::Host, 300),
    Line(
        2,
        "Nothing for an hour. ~ Then, um, one tone, thinner than a hair.",
        Shot::Guest,
        400,
    ),
    Line(
        2,
        "It had been calling us all along, and we were the ones who stopped listening.",
        Shot::Guest,
        1_400,
    ),
    Line(
        1,
        "A year of silence for one wrong setting?",
        Shot::Drawing,
        300,
    ),
    Line(
        2,
        "One damned number in one file. Like, a single digit.",
        Shot::Drawing,
        400,
    ),
    Line(1, "What did it sound like to you?", Shot::Both, 300),
    Line(
        2,
        "Like rain on a tin roof, very far away.",
        Shot::Both,
        300,
    ),
    Line(
        2,
        "We wrote it on the wall, and it is still there.",
        Shot::Both,
        700,
    ),
    Line(1, "Can we see the wall?", Shot::Both, 400),
    Line(
        2,
        "After the break, if you can find the light.",
        Shot::Both,
        500,
    ),
    Line(1, "Then we walk over there now.", Shot::Both, 500),
    Line(2, "Careful with the cables on the floor.", Shot::Both, 500),
    Line(1, "They look older than the dish.", Shot::Both, 500),
    Line(2, "Some of them are, and they still work.", Shot::Both, 500),
];

/// What is spoken over the clapper, in English and in Portuguese: pauses,
/// sounds that mean nothing, and the same word meaning something once.
const ENGLISH: [Line; 9] = [
    Line(1, "The first night was quiet and long.", Shot::Both, 500),
    Line(1, "We had tea and one good chair.", Shot::Both, 500),
    Line(
        1,
        "So, um, the dish turned to the north.",
        Shot::Both,
        1_500,
    ),
    Line(1, "It sounded like rain on a tin roof.", Shot::Both, 400),
    Line(1, "It was, like, very far away.", Shot::Both, 2_000),
    Line(1, "And then, uh, somebody answered us.", Shot::Both, 400),
    Line(1, "We wrote it all down on the wall.", Shot::Both, 500),
    Line(1, "The wall is still there today.", Shot::Both, 500),
    Line(1, "You can read it from the door.", Shot::Both, 500),
];
const PORTUGUESE: [Line; 9] = [
    Line(1, "A primeira noite foi calma e longa.", Shot::Both, 500),
    Line(1, "A gente tinha café e uma cadeira boa.", Shot::Both, 500),
    Line(
        1,
        "Aí, hum, a antena virou para o norte.",
        Shot::Both,
        1_500,
    ),
    Line(1, "Eu conhecia esse tipo de sinal.", Shot::Both, 400),
    Line(1, "Era, tipo, um sussurro bem longe.", Shot::Both, 2_000),
    Line(
        1,
        "E alguém respondeu, né, no fim da noite.",
        Shot::Both,
        400,
    ),
    Line(1, "Escrevemos tudo na parede da sala.", Shot::Both, 500),
    Line(1, "A parede continua lá até hoje.", Shot::Both, 500),
    Line(1, "Dá para ler da porta.", Shot::Both, 500),
];

/// `lines` one after the other from `from` seconds on, each word on a frame.
fn said(lines: &[Line], from: u64) -> Said {
    let frame = |count: u64| Duration::from_millis(count * 1_000 / RATE);
    let mut at = from * RATE;
    let mut out = Said {
        words: Vec::new(),
        lines: Vec::new(),
        shots: Vec::new(),
    };
    for Line(speaker, text, shot, pause) in lines {
        let start = at;
        for word in text.split_whitespace() {
            if word == "~" {
                at += RATE * 6 / 5;
                continue;
            }
            let lasts = 4 + word.chars().count() as u64;
            out.words.push(ReadWord {
                text: word.into(),
                start: frame(at),
                end: frame(at + lasts),
                speaker: Some(*speaker),
            });
            at += lasts + 2;
        }
        at -= 2;
        out.lines.push(SourceRange {
            start: frame(start),
            end: frame(at),
        });
        if out.shots.last().is_none_or(|(_, last)| last != shot) {
            out.shots.push((frame(start).as_secs_f64(), *shot));
        }
        at += pause * RATE / 1_000;
    }
    out
}

/// The sound of `words` over `seconds`, beside a hum: a tone a word, of a
/// pitch of its own, that starts and ends at once.
fn voiced(words: &[ReadWord], seconds: u64) -> Vec<u8> {
    let turn = std::f64::consts::TAU;
    let mut sound: Vec<f64> = (0..seconds * SAMPLES)
        .map(|n| 0.008 * (turn * 60. * n as f64 / SAMPLES as f64).sin())
        .collect();
    for (nth, word) in words.iter().enumerate() {
        let base = if word.speaker == Some(1) { 170. } else { 330. };
        let pitch = base * (1. + 0.06 * (nth * 7 % 5) as f64);
        let (start, end) = (word.start.as_secs_f64(), word.end.as_secs_f64());
        let first = (start * SAMPLES as f64) as usize;
        let count = ((end - start) * SAMPLES as f64) as usize;
        for (n, sample) in sound.iter_mut().skip(first).take(count).enumerate() {
            let at = n as f64 / SAMPLES as f64;
            let edge = (at / 0.002).min((end - start - at) / 0.010).clamp(0., 1.);
            let tone = (turn * pitch * at).sin() + 0.4 * (turn * 2. * pitch * at).sin();
            *sample += 0.34 * edge * tone;
        }
    }
    let size = sound.len() as u32 * 2;
    let mut wave = Vec::with_capacity(size as usize + 44);
    wave.extend(b"RIFF");
    wave.extend((size + 36).to_le_bytes());
    wave.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wave.extend((SAMPLES as u32).to_le_bytes());
    wave.extend((SAMPLES as u32 * 2).to_le_bytes());
    wave.extend(b"\x02\0\x10\0data");
    wave.extend(size.to_le_bytes());
    for sample in sound {
        wave.extend(((sample.clamp(-1., 1.) * 32_767.) as i16).to_le_bytes());
    }
    wave
}

fn between(stretches: impl Iterator<Item = [f64; 2]>) -> String {
    let all: Vec<String> = stretches
        .map(|[from, to]| format!("between(t,{from:.3},{to:.3})"))
        .collect();
    if all.is_empty() {
        "0".into()
    } else {
        all.join("+")
    }
}

impl Stage<'_> {
    /// A film of `seconds`: `people` before `ground`, `under` drawn behind
    /// them and `over` on top, each ending in a comma, and `said` by whoever
    /// it is.
    fn film(
        &self,
        (file, seconds): (&Path, u64),
        [ground, under, over]: [&str; 3],
        people: &[Person],
        said: &Said,
    ) -> anyhow::Result<()> {
        // The longest one is heard, not looked at, and takes the time of
        // four. Two people get as many pixels as a camera gives them: each
        // window shows a part of the picture.
        let (height, rate) = match people.len() {
            _ if seconds > 300 => (360, "3000k"),
            0 | 1 => (720, "3000k"),
            _ => (1080, "6000k"),
        };
        let size = format!("{}x{height}", height * 16 / 9);
        let dir = self.scratch("talk")?;
        let sound = dir.join("said.wav");
        std::fs::write(&sound, voiced(&said.words, seconds))?;
        let mut args: Vec<String> = ["-f", "lavfi", "-i"].map(Into::into).into();
        args.push(format!(
            "{ground}:s={size}:r={RATE}:d={seconds},{under}null"
        ));
        args.extend(["-i".into(), sound.display().to_string()]);
        let mut graph = String::new();
        let mut last = "0:v".to_owned();
        for (n, person) in people.iter().enumerate() {
            let speaks = between(
                (said.lines.iter())
                    .filter(|line| {
                        (said.words.iter())
                            .find(|word| word.start == line.start)
                            .is_some_and(|word| word.speaker == Some(person.speaker))
                    })
                    .map(|line| [line.start.as_secs_f64(), line.end.as_secs_f64()]),
            );
            let [from, to] = person.seen;
            for (open, picture) in PEOPLE[person.speaker as usize - 1].iter().enumerate() {
                let drawn = dir.join(format!("{}-{open}.png", person.speaker));
                std::fs::write(&drawn, picture)?;
                let index = 2 + n * 2 + open;
                args.extend(
                    [
                        "-loop",
                        "1",
                        "-framerate",
                        &RATE.to_string(),
                        "-t",
                        &seconds.to_string(),
                        "-i",
                    ]
                    .map(Into::into),
                );
                args.push(drawn.display().to_string());
                let mouth = if open == 1 {
                    format!("*lt(mod(t,0.32),0.16)*({speaks})")
                } else {
                    String::new()
                };
                let next = format!("v{index}");
                let tall = (f64::from(height) * person.tall) as u32 / 2 * 2;
                // Whoever sits higher shows more of the shirt, down to the
                // foot of the picture: the last rows drawn, longer.
                let below = (f64::from(height) * person.chest) as u32 / 2 * 2;
                let chest = if below > 0 {
                    format!(
                        "split[a{index}][b{index}];\
                         [b{index}]crop=iw:2:0:ih-2,scale=iw:{below}[c{index}];\
                         [a{index}][c{index}]vstack,"
                    )
                } else {
                    String::new()
                };
                graph += &format!(
                    "[{index}:v]scale=-2:{tall},{chest}null[p{index}];\
                     [{last}][p{index}]overlay=x='W*({})-w/2+3*sin(t*1.3+{n})':y='H*{}-h':\
                     enable='gte(t,{from:.3})*lt(t,{to:.3}){mouth}'[{next}];",
                    person.x, person.bottom,
                );
                last = next;
            }
        }
        graph += &format!("[{last}]{over}format=yuv420p[out]");
        args.extend(["-filter_complex".into(), graph]);
        args.extend(
            [
                "-map",
                "[out]",
                "-map",
                "1:a",
                "-c:v",
                "libopenh264",
                "-b:v",
                rate,
                "-c:a",
                "aac",
                "-b:a",
                "160k",
                "-t",
            ]
            .map(Into::into),
        );
        args.push(seconds.to_string());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        make(&self.ffmpeg, &args, file)?;
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    /// A highlight a search found, from line `first` to `last` of `said`,
    /// made into a video.
    fn found(
        &self,
        source: SourceVideoId,
        said: &Said,
        (first, last): (usize, usize),
        (strongest, strong): (Option<usize>, &[usize]),
        (title, opening): (&str, &str),
    ) -> anyhow::Result<(VideoProjectId, HighlightPiece)> {
        let stretch = SourceRange {
            start: said.lines[first].start,
            end: said.lines[last].end,
        };
        self.made(&self.kept(
            source,
            stretch,
            (
                strongest.map(|line| said.lines[line]),
                strong.iter().map(|line| said.lines[*line]).collect(),
            ),
            (title, opening),
        ))
    }

    /// A highlight a search found and the user kept.
    fn kept(
        &self,
        source: SourceVideoId,
        stretch: SourceRange,
        (strongest, strong): (Option<SourceRange>, Vec<SourceRange>),
        (title, opening): (&str, &str),
    ) -> Highlight {
        let mut highlight = Highlight::suggested(
            source,
            ProposedHighlight {
                stretch,
                title: title.into(),
                opening: opening.into(),
                strongest,
                strong,
                reason: "It sets a question and answers it in one line.".into(),
                kind: HighlightKind::Story,
            },
            (JobId::new(), FoundIn::Speech),
            self.now,
        );
        highlight.state = HighlightState::Kept;
        highlight
    }

    /// Whoever is made from now on in the channel is as plain as what it
    /// was cut from: a channel's first video has an opening line and its
    /// pauses shortened, and a journey turns those on itself.
    pub(super) fn plain(&self) -> anyhow::Result<()> {
        HighlightMakingRepository::save_last_options(
            &self.db,
            self.bardo.profile().id,
            Some(self.space.id),
            &BatchOptions::default(),
        )?;
        Ok(())
    }

    /// Two people at the dish: both in the picture, each alone in it, and a
    /// drawing with nobody.
    pub(super) fn talk(&mut self) -> anyhow::Result<Value> {
        self.plain()?;
        let file = self.sources_dir()?.join("the-night-shift.mp4");
        let said = said(&NIGHT, 1);
        let seconds = 92;
        let mut people = Vec::new();
        let mut drawing = [0.; 2];
        // Each alone before a wall of their own: a change of picture that
        // moves nobody's surroundings is no change of shot to ffmpeg.
        let mut walls = String::new();
        for (n, (from, shot)) in said.shots.iter().enumerate() {
            let to = said.shots.get(n + 1).map_or(seconds as f64, |next| next.0);
            let someone = |speaker, x: f64, [tall, chest]: [f64; 2]| Person {
                speaker,
                x: x.to_string(),
                bottom: 1.,
                tall,
                chest,
                seen: [*from, to],
            };
            match shot {
                Shot::Both => {
                    people.extend([someone(1, 0.25, [0.6, 0.14]), someone(2, 0.75, [0.6, 0.14])])
                }
                Shot::Host => people.push(someone(1, 0.4, [0.9, 0.])),
                Shot::Guest => people.push(someone(2, 0.6, [0.9, 0.])),
                Shot::Drawing => drawing = [*from, to],
            }
            let wall = match shot {
                Shot::Host => "0xcfdde4",
                Shot::Guest => "0x16313a",
                Shot::Both | Shot::Drawing => continue,
            };
            walls +=
                &format!("drawbox=color={wall}@1:t=fill:enable='gte(t,{from:.3})*lt(t,{to:.3})',");
        }
        let on = format!("enable='gte(t,{:.3})*lt(t,{:.3})'", drawing[0], drawing[1]);
        let dish: String = [
            (0., 0., 1., 1., "0xf4f1e8"),
            (0.3, 0.3, 0.4, 0.06, "0x2f6f58"),
            (0.36, 0.36, 0.28, 0.06, "0x2f6f58"),
            (0.42, 0.42, 0.16, 0.06, "0x2f6f58"),
            (0.48, 0.48, 0.04, 0.34, "0x24324a"),
            (0.4, 0.82, 0.2, 0.04, "0x24324a"),
        ]
        .iter()
        .map(|(x, y, w, h, color)| {
            format!("drawbox=x=iw*{x}:y=ih*{y}:w=iw*{w}:h=ih*{h}:color={color}@1:t=fill:{on},")
        })
        .collect();
        self.film(
            (&file, seconds),
            [
                "gradients=c0=0x1b2a41:c1=0xb98a5a:speed=0.001",
                &walls,
                &dish,
            ],
            &people,
            &said,
        )?;
        let changes = (said.shots.iter().skip(1))
            .map(|(at, _)| Duration::from_secs_f64(*at))
            .collect();
        let (source, _) = self.source(
            &file,
            "https://www.youtube.com/watch?v=N1ghtSh1ft0",
            "The night shift at the dish",
            said.words.clone(),
            changes,
        )?;
        let (video, _) = self.found(
            source,
            &said,
            (4, 13),
            (Some(8), &[7, 12]),
            (
                "The night the dish heard it again",
                "Who was in the damn room?",
            ),
        )?;
        // What the person keeps to put on it: the channel's mark and a
        // soundtrack.
        let dir = self.scratch("night")?;
        self.mark(&dir)?;
        self.make(
            &["aevalsrc='0.3*sin(2*PI*220*t)*(0.6+0.4*sin(2*PI*t))':s=48000:d=60"],
            &[],
            &dir.join("Night bed.wav"),
        )?;
        // Footage of the user's own, with a loud sound that a highlight drops.
        self.make(
            &[
                "testsrc2=s=1280x720:r=30:d=4",
                "aevalsrc='0.5*sin(2*PI*880*t)':s=48000:d=4",
            ],
            &["-pix_fmt", "yuv420p", "-c:v", "libopenh264", "-c:a", "aac"],
            &dir.join("Rooftop interview.mp4"),
        )?;
        self.leave(&dir)?;
        Ok(json!({ "video": video.to_string() }))
    }

    /// A mark for the channel: a ring on a see-through ground.
    fn mark(&self, dir: &Path) -> anyhow::Result<()> {
        self.make(
            &["color=c=0xf2b33d:s=240x240:d=1,format=rgba,\
               geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':\
               a='255*between(hypot(X-120,Y-120),70,112)'"],
            &["-frames:v", "1"],
            &dir.join("Archives mark.png"),
        )
    }

    /// The same things said over a clapper in English and in Portuguese:
    /// the picture is white for a frame as each word starts.
    pub(super) fn fillers(&mut self) -> anyhow::Result<Value> {
        let dir = self.scratch("mark")?;
        self.mark(&dir)?;
        self.leave(&dir)?;
        let mut made = serde_json::Map::new();
        let portuguese = (self.bardo.channels()?.into_iter())
            .find(|channel| channel.details.name() == "Vozes do Mar")
            .ok_or_else(|| anyhow!("no Vozes do Mar: run seed-showcase first"))?;
        for (channel, lines, name, title) in [
            (None, &ENGLISH, "said-with-pauses.mp4", "Said with pauses"),
            (
                Some(portuguese),
                &PORTUGUESE,
                "dito-com-pausas.mp4",
                "Dito com pausas",
            ),
        ] {
            if let Some(channel) = channel {
                self.space = channel;
            }
            self.plain()?;
            let file = self.sources_dir()?.join(name);
            let said = said(lines, 1);
            // A source is a minute long at least.
            let seconds = (said.lines[8].end.as_secs() + 2).max(62);
            let starts = between((said.words.iter()).map(|word| {
                let at = word.start.as_secs_f64();
                [at - 0.005, at + 0.03]
            }));
            self.film(
                (&file, seconds),
                [
                    "testsrc2=alpha=255",
                    "",
                    &format!(
                        "drawbox=x=0:y=ih/3:w=iw:h=ih/3:color=black@1:t=fill,\
                         drawbox=x=0:y=ih/3:w=iw:h=ih/3:color=white@1:t=fill:enable='{starts}',"
                    ),
                ],
                &[],
                &said,
            )?;
            let (source, _) = self.source(&file, "", title, said.words.clone(), Vec::new())?;
            let (video, _) = self.found(source, &said, (2, 6), (None, &[]), (title, ""))?;
            made.insert(title.into(), json!(video.to_string()));
            if name.starts_with("said") {
                self.shelf(source, &said)?;
            }
        }
        Ok(Value::Object(made))
    }

    /// Six more of the film with pauses, kept and not made yet.
    fn shelf(&self, source: SourceVideoId, said: &Said) -> anyhow::Result<()> {
        for (first, last, title, opening) in [
            (1, 4, "Tea and one good chair", "One good chair?"),
            (2, 5, "Somebody answered", "Who answered them?"),
            (3, 6, "Like rain on a tin roof", "What did it sound like?"),
            (0, 3, "The coffee went cold", "Who let it go cold?"),
            (1, 5, "A tone that came back", "What came back?"),
            (2, 7, "Written down twice", "Why write it twice?"),
        ] {
            let stretch = SourceRange {
                start: said.lines[first].start,
                end: said.lines[last].end,
            };
            let strongest = Some(said.lines[last]);
            self.db.save_highlight(&self.kept(
                source,
                stretch,
                (strongest, Vec::new()),
                (title, opening),
            ))?;
        }
        Ok(())
    }

    /// A highlight where nobody speaks.
    pub(super) fn hush(&mut self) -> anyhow::Result<Value> {
        self.plain()?;
        let file = self.sources_dir()?.join("the-dish-turns.mp4");
        let nothing = said(&[], 0);
        // The sky, with nobody in it, and then a drawing of a robot on paper.
        let robot: String = [
            [0, 0, 1280, 720, 0xf4efe0],
            [500, 150, 280, 200, 0x202020],
            [508, 158, 264, 184, 0xf4efe0],
            [560, 210, 40, 40, 0x202020],
            [680, 210, 40, 40, 0x202020],
            [570, 290, 140, 8, 0x202020],
            [636, 90, 8, 60, 0x202020],
            [460, 370, 360, 250, 0x202020],
            [468, 378, 344, 234, 0xf4efe0],
            [380, 400, 80, 8, 0x202020],
            [820, 400, 80, 8, 0x202020],
        ]
        .iter()
        .map(|[x, y, w, h, color]| {
            format!("drawbox=x={x}:y={y}:w={w}:h={h}:c=0x{color:06x}:t=fill:enable='gte(t,22)',")
        })
        .collect();
        self.film(
            (&file, 62),
            ["gradients=c0=0x0d1520:c1=0x3a5f7d:speed=0.02", &robot, ""],
            &[],
            &nothing,
        )?;
        let (source, _) = self.source(&file, "", "The dish turns", Vec::new(), Vec::new())?;
        let (video, _) = self.highlight(source, "The dish turns", 15..30)?;
        Ok(json!({ "video": video.to_string() }))
    }

    /// A highlight of six and a half minutes: more voice than is changed in
    /// one request.
    pub(super) fn long(&mut self) -> anyhow::Result<Value> {
        self.plain()?;
        let file = self.sources_dir()?.join("the-long-shift.mp4");
        let mut long = said(&[], 0);
        let mut at = 1;
        while at < 400 {
            let one = said(&NIGHT[4..14], at);
            at = one.lines.last().map_or(at, |line| line.end.as_secs() + 2);
            long.words.extend(one.words);
            long.lines.extend(one.lines);
        }
        self.film(
            (&file, 430),
            ["gradients=c0=0x0d1520:c1=0x3a5f7d:speed=0.001", "", ""],
            &[],
            &long,
        )?;
        let words = long.words.clone();
        let (source, _) = self.source(&file, "", "The long shift", words, Vec::new())?;
        let (video, _) = self.highlight(source, "The long shift", 5..395)?;
        // Two more, kept: one is too long for X, the other for YouTube too.
        for (title, seconds) in [
            ("Two and a half minutes", 5..155),
            ("Three and a half minutes", 160..370),
        ] {
            self.db.save_highlight(&Highlight::marked(
                source,
                SourceRange {
                    start: Duration::from_secs(seconds.start),
                    end: Duration::from_secs(seconds.end),
                },
                title,
                self.now,
            ))?;
        }
        Ok(json!({ "video": video.to_string() }))
    }

    /// A highlight of one person who walks across a wide picture.
    pub(super) fn walker(&mut self) -> anyhow::Result<Value> {
        self.plain()?;
        let file = self.sources_dir()?.join("walk-to-the-dish.mp4");
        let said = said(&NIGHT, 1);
        self.film(
            (&file, 70),
            ["gradients=c0=0x1b2a41:c1=0xd98e4a:speed=0.001", "", ""],
            &[Person {
                speaker: 2,
                // From a fifth of the picture to four fifths in twenty
                // seconds.
                x: "0.2+0.6*clip(t-10,0,20)/20".into(),
                bottom: 1.,
                tall: 0.75,
                chest: 0.,
                seen: [0., 70.],
            }],
            &said,
        )?;
        let words = said.words.clone();
        let (source, _) = self.source(&file, "", "The walk to the dish", words, Vec::new())?;
        let (video, _) = self.highlight(source, "The walk to the dish", 10..30)?;
        Ok(json!({ "video": video.to_string() }))
    }

    /// Lessons with a small camera over the screen: in the lower right
    /// corner, in the upper left one with a border, and one that melts into
    /// the screen, whose sides nobody can tell.
    pub(super) fn camera(&mut self) -> anyhow::Result<Value> {
        self.plain()?;
        let dir = self.sources_dir()?;
        let said = said(&NIGHT, 1);
        let mut made = serde_json::Map::new();
        for (name, title, (x, y), border, hidden) in [
            (
                "lesson-right.mp4",
                "A lesson with its camera",
                (0.84, 0.81),
                false,
                false,
            ),
            (
                "lesson-left.mp4",
                "A lesson framed in white",
                (0.15, 0.20),
                true,
                false,
            ),
            (
                "lesson-hidden.mp4",
                "A lesson whose camera hides",
                (0.84, 0.81),
                false,
                true,
            ),
        ] {
            let (left, top) = ((x * 1280.) as i32 - 128, (y * 720.) as i32 - 96);
            let camera = match (hidden, border) {
                (true, _) => String::new(),
                (_, true) => format!(
                    "drawbox=x={}:y={}:w=264:h=200:color=white@1:t=fill,\
                     drawbox=x={left}:y={top}:w=256:h=192:color=0x24324a@1:t=fill,",
                    left - 4,
                    top - 4
                ),
                _ => format!("drawbox=x={left}:y={top}:w=256:h=192:color=0x24324a@1:t=fill,"),
            };
            let file = dir.join(name);
            // A page with squares, and a bar that grows as the lesson goes.
            let page = format!(
                "drawgrid=w=80:h=60:t=2:c=0xc8c0b0@1,\
                 drawbox=x=160:y=300:w=640:h=8:color=0x2f6f58@1:t=fill,\
                 drawbox=x=160:y=400:w='40+10*t':h=40:color=0x2f6f58@1:t=fill,{camera}"
            );
            self.film(
                (&file, 70),
                ["color=c=0xf4f1e8", &page, ""],
                &[Person {
                    speaker: 2,
                    x: x.to_string(),
                    bottom: f64::from(top + 192) / 720.,
                    tall: 0.25,
                    chest: 0.,
                    seen: [0., 70.],
                }],
                &said,
            )?;
            let words = said.words.clone();
            let (source, _) = self.source(&file, "", title, words, Vec::new())?;
            let (video, _) = self.highlight(source, title, 10..25)?;
            made.insert(title.into(), json!(video.to_string()));
        }
        Ok(Value::Object(made))
    }
}
