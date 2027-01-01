-- A script of three sentences and one of some minutes, neither narrated.
-- Written by write.py.

INSERT INTO script (project_id, profile_id, text, updated_at)
SELECT id, profile_id, 'A satellite as small as a car left for the edge of the map. Its dish was made to whisper across the dark. For years the whisper was all we had.', created_at FROM video_project WHERE title = 'The cosmonaut who was erased'
ON CONFLICT (project_id) DO UPDATE SET text = excluded.text, source_generation_id = NULL, pending_generation_id = NULL;

INSERT INTO script (project_id, profile_id, text, updated_at)
SELECT id, profile_id, 'Nobody has been back to Neptune since 1989. One machine went there, once, and it stayed for a few hours. Everything we know from close by was learned on that single night.

The story starts with a planet found on paper. In the 1840s astronomers could not make Uranus behave. It ran ahead of its tables, then it fell behind them. Something unseen was pulling on it. In Paris, Urbain Le Verrier sat down with a pen and worked out where that something had to be. He did not own a telescope fit for the search. He wrote to an observatory in Berlin instead. The letter arrived on the twenty-third of September 1846. Johann Galle pointed his telescope that same evening. Within an hour he had a star that was on no map. It was less than one degree from the place in the letter. The next night it had moved. It was no star.

For more than a century Neptune stayed a blue dot. It is thirty times farther from the Sun than we are. Sunlight takes four hours to get there. A summer on Neptune lasts forty years. Since the night it was found, it has gone around the Sun only once. Telescopes showed a disc, a moon and very little else. Some people thought they saw a ring. Others looked and saw nothing. The only way to know was to go.

The road opened by luck. In the late 1970s the four giant planets stood in a line that comes back every 176 years. A probe could borrow speed from one to reach the next. Engineers called the plan the Grand Tour. Congress looked at the price and said no. So they built two smaller probes, and promised only Jupiter and Saturn. They kept the rest to themselves. Voyager 2 left Florida in August 1977 with a camera, a tape recorder and a computer weaker than a car key. Nobody had signed a paper that said Neptune.

The trip almost ended in the first year. A receiver failed, and the spare was faulty too. From then on the probe could hear Earth on one narrow note, and the note drifted with the temperature. The team learned to guess where it would be. They sang to the machine in the key it could still hear. They did it every day, for the rest of the mission.

Jupiter came in 1979, and Saturn in 1981. There the platform that turned the camera got stuck. It had been moved too fast, too often, and its oil had gone. Engineers on Earth broke copies of it until they understood. Then they warmed and cooled the real one, one and a half billion kilometres away, until it moved again. After that they turned it slowly. Uranus came in 1986, and the probe passed it in a day. Ahead was one more planet and three and a half years of dark.

There were people who wanted to stop there. The mission had done what it had promised, and more. Money was short, and a new shuttle needed all of it. A letter went around with the cost of each extra year. Somebody answered it with a photograph of Uranus and a single question on the back. What if the next one is better? The money was found. It was less than what the country spent on chewing gum.

Those years were not idle. The light out there is nine hundred times weaker than here. A picture would take many seconds, and the probe would smear it by moving. So the team taught the whole spacecraft to turn while it looked, like a passenger following a tree from a train. They taught it to stay still with jets that fired for a few thousandths of a second. They wrote new programs for a computer that was twelve years old. They sent them by radio, and waited hours to hear if they had arrived.

The signal was the other problem. By the time it reached Earth it was twenty billion times weaker than a watch battery. One antenna was not enough. They joined dishes in California, in Spain and in Australia. They borrowed a radio telescope in New Mexico, all twenty-seven dishes of it. For a few weeks in 1989 half the planet was one ear.

In June the blue dot became a place. There was a dark storm on it, as wide as the Earth. There were white clouds over it, thin and high, like feathers. Nobody had expected weather. Neptune gets so little heat that its air should be still. Instead, the winds were the fastest ever measured on a planet. They ran at two thousand kilometres an hour, and they ran backwards. We still argue about what drives them.

Then came the rings. From Earth they had looked like pieces, arcs with gaps between them. Up close they were whole, but lumpy, like a rope with knots. The probe also found six moons that no one had seen. One of them was bigger than a moon that had been known for forty years. It had been hiding in the glare.

The closest moment came on the twenty-fifth of August. It was four in the morning in Pasadena. The room was full, and it was quiet. Voyager 2 passed five thousand kilometres over the clouds of the north pole. It was the closest it had been to anything since it left home. There was no way to steer it now. The order had been sent long before, and the answer was four hours behind. If it had hit something, they would have learned it at breakfast.

It had one more stop. Triton is the largest moon of Neptune, and it goes around the wrong way. A moon born with its planet does not do that. Triton was a traveller, and Neptune caught it. The probe found a pink and blue world with a skin like a melon. It was the coldest place ever seen, at minus two hundred and thirty-five degrees. At that cold, air falls as frost. And still, something was moving. In the pictures there were dark plumes, eight kilometres tall, leaning in the wind. They were geysers. The sun, weak as it is, was warming the ice from below until it burst.

The pictures came down line by line. Each took several minutes to cross a screen. People stood in front of the monitors with coffee that had gone cold. A geologist who had studied ice all her life sat on the floor. She had expected craters, and there were almost none. A surface with no craters is a young one. Something had painted Triton again, and not long ago. She asked for the picture once more, and then once more. Outside, the sun had come up over the car park and nobody had noticed.

Five hours after Neptune, it was over. The probe looked back once, at two thin crescents side by side. Then the cameras had nothing left to see. They were switched off to save power, and they have been off since. The people in the room had worked on it for twelve years, and some for seventeen. A few of them cried. One of them said that it was like meeting a friend at a station, between two trains.

What came after is mostly silence. Plans were drawn for a return, and then put in drawers. A trip takes twelve years, and no one who pays for it will still be in office. The line of planets that helped in 1977 will not come back before 2153. Telescopes have improved, and they show us that the dark storm is gone. Others have come and gone since. We watch them as we watch a city from a plane.

Voyager 2 is still going. In 2018 it left the bubble of the Sun''s wind, and became the second machine to touch the space between the stars. It is more than twenty billion kilometres away. It has enough power for a few more years. Each year the team turns something off, so that the rest can go on. The heater of one instrument has been cold for years, and the instrument still answers. Nobody knows why. They are careful not to ask too loudly.

One day it will stop answering. It will keep moving all the same. In forty thousand years it will pass a small red star that has no name you would know. It carries a gold record with a greeting in fifty-five languages and the sound of rain. No one may ever play it. But it was there, over the clouds of Neptune, for one night. It was the only one of us who ever was.', created_at FROM video_project WHERE title = 'The station that fell on Australia'
ON CONFLICT (project_id) DO UPDATE SET text = excluded.text, source_generation_id = NULL, pending_generation_id = NULL;
