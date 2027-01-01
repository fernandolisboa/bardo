# The recordings of the capture journeys

A performance capture needs a person who talks to the camera, and the analysis of a take runs on the processor for real. So these are real recordings, cut from films that NASA publishes. `make.py` makes all of them, with the ElevenLabs answers that go with each:

```
python3 e2e/qa/recordings/make.py <work folder> [ffmpeg]
```

It fetches the three films once (420 MB, checked by SHA-256) into the work folder. It needs an ffmpeg with `libx264` and `libmp3lame`; Bardo's own has neither.

| File | What it is for |
| --- | --- |
| `upright.mp4` | 62 s, upright, one seated speaker. Two takes with clean checks and a last sentence longer than a take may be. |
| `problems.mp4` | 36 s, landscape. In its three takes: a second person, a head turned away, and nobody in the picture. |
| `short.mp4` | 5 s, one take, for the takes on BytePlus. |
| `short-film-rate.mp4` | The same at 23.976 frames a second, under the 24 BytePlus takes. |
| `portrait.jpg` | The seated speaker, for a narrator who appears as a photo. |
| `set.jpg` | A room, for the set behind a depth figure. |

Each `.txt` is the script of the recording of its name. What the speaker says is not the script: the words' times are made by `make.py`, and the sound is the film's own, so a mouth and its voice move together.

## Where they come from

NASA's material is not under copyright in the United States, and NASA asks that it is not used to suggest that it endorses a product. Nothing here does: the recordings are test data and ship in no release. Nobody's face, body or movement is changed; the films are only cut, cropped and joined.

| Film | NASA id |
| --- | --- |
| The seated speaker | `GSFC_20180124_m12825_SarahJones` |
| The standing speaker | `GSFC_20180124_m12825_Katelynn_Greer` |
| The control room | `jsc2021m000184__Artemis-1_Flight-Control-Room_Simulation_B-roll_211101` |
