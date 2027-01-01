-- A Short and a long video of one channel with the same narration, and no plan.
-- Written by write.py.

DELETE FROM scene_plan WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The cosmonaut who was erased');
DELETE FROM narration WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The cosmonaut who was erased');
INSERT INTO script (project_id, profile_id, text, updated_at)
SELECT id, profile_id, 'Voyager left in 1977. The first probe is 24.9 billion kilometers away and the second 20.8. Twenty-five people waited. Carl Sagan said we are made of star stuff. The signal faded slowly. Nobody knows why. The team kept listening. They still listen today.', created_at FROM video_project WHERE title = 'The cosmonaut who was erased'
ON CONFLICT (project_id) DO UPDATE SET text = excluded.text, source_generation_id = NULL, pending_generation_id = NULL;
INSERT INTO narration (project_id, id, profile_id, text, source, voice_provider, voice_id, voice_name, stability, similarity,
    style, speed, billed_characters, model, audio_file, duration_ms, generated_at)
SELECT id, new_id(), profile_id, 'Voyager left in 1977. The first probe is 24.9 billion kilometers away and the second 20.8. Twenty-five people waited. Carl Sagan said we are made of star stuff. The signal faded slowly. Nobody knows why. The team kept listening. They still listen today.', 'generated', 'elevenlabs', 'voice-archivist', 'Archivist', 50, 75, 0, 100,
    253, 'eleven_v4', keep(id, 'e2e/qa/cassettes/media/voice-moon.mp3', 'narration-state.mp3'), 19755, created_at
FROM video_project WHERE title = 'The cosmonaut who was erased';
INSERT INTO narration_word (narration_id, position, text_start, text_end, start_ms, end_ms)
SELECT n.id, w.key, w.value ->> 0, w.value ->> 1, w.value ->> 2, w.value ->> 3
FROM narration n JOIN video_project v ON v.id = n.project_id, json_each('[[0,7,120,575],[8,12,615,935],[13,15,975,1205],[16,21,1245,1610],[22,25,1950,2225],[26,31,2265,2630],[32,37,2670,3035],[38,40,3075,3305],[41,45,3345,3665],[46,53,3705,4160],[54,64,4200,4790],[65,69,4830,5150],[70,73,5190,5465],[74,77,5505,5780],[78,84,5820,6230],[85,90,6270,6635],[91,102,6975,7610],[103,109,7650,8060],[110,117,8100,8555],[118,122,8895,9215],[123,128,9255,9620],[129,133,9660,9980],[134,136,10020,10250],[137,140,10290,10565],[141,145,10605,10925],[146,148,10965,11195],[149,153,11235,11555],[154,160,11595,12005],[161,164,12345,12620],[165,171,12660,13070],[172,177,13110,13475],[178,185,13515,13970],[186,192,14310,14720],[193,198,14760,15125],[199,203,15165,15485],[204,207,15825,16100],[208,212,16140,16460],[213,217,16500,16820],[218,228,16860,17450],[229,233,17790,18110],[234,239,18150,18515],[240,246,18555,18965],[247,253,19005,19415]]') w WHERE v.title = 'The cosmonaut who was erased';

UPDATE video_project SET video_format = 'short' WHERE title = 'The cosmonaut who was erased';

DELETE FROM scene_plan WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The station that fell on Australia');
DELETE FROM narration WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The station that fell on Australia');
INSERT INTO script (project_id, profile_id, text, updated_at)
SELECT id, profile_id, 'Voyager left in 1977. The first probe is 24.9 billion kilometers away and the second 20.8. Twenty-five people waited. Carl Sagan said we are made of star stuff. The signal faded slowly. Nobody knows why. The team kept listening. They still listen today.', created_at FROM video_project WHERE title = 'The station that fell on Australia'
ON CONFLICT (project_id) DO UPDATE SET text = excluded.text, source_generation_id = NULL, pending_generation_id = NULL;
INSERT INTO narration (project_id, id, profile_id, text, source, voice_provider, voice_id, voice_name, stability, similarity,
    style, speed, billed_characters, model, audio_file, duration_ms, generated_at)
SELECT id, new_id(), profile_id, 'Voyager left in 1977. The first probe is 24.9 billion kilometers away and the second 20.8. Twenty-five people waited. Carl Sagan said we are made of star stuff. The signal faded slowly. Nobody knows why. The team kept listening. They still listen today.', 'generated', 'elevenlabs', 'voice-archivist', 'Archivist', 50, 75, 0, 100,
    253, 'eleven_v4', keep(id, 'e2e/qa/cassettes/media/voice-moon.mp3', 'narration-state.mp3'), 19755, created_at
FROM video_project WHERE title = 'The station that fell on Australia';
INSERT INTO narration_word (narration_id, position, text_start, text_end, start_ms, end_ms)
SELECT n.id, w.key, w.value ->> 0, w.value ->> 1, w.value ->> 2, w.value ->> 3
FROM narration n JOIN video_project v ON v.id = n.project_id, json_each('[[0,7,120,575],[8,12,615,935],[13,15,975,1205],[16,21,1245,1610],[22,25,1950,2225],[26,31,2265,2630],[32,37,2670,3035],[38,40,3075,3305],[41,45,3345,3665],[46,53,3705,4160],[54,64,4200,4790],[65,69,4830,5150],[70,73,5190,5465],[74,77,5505,5780],[78,84,5820,6230],[85,90,6270,6635],[91,102,6975,7610],[103,109,7650,8060],[110,117,8100,8555],[118,122,8895,9215],[123,128,9255,9620],[129,133,9660,9980],[134,136,10020,10250],[137,140,10290,10565],[141,145,10605,10925],[146,148,10965,11195],[149,153,11235,11555],[154,160,11595,12005],[161,164,12345,12620],[165,171,12660,13070],[172,177,13110,13475],[178,185,13515,13970],[186,192,14310,14720],[193,198,14760,15125],[199,203,15165,15485],[204,207,15825,16100],[208,212,16140,16460],[213,217,16500,16820],[218,228,16860,17450],[229,233,17790,18110],[234,239,18150,18515],[240,246,18555,18965],[247,253,19005,19415]]') w WHERE v.title = 'The station that fell on Australia';

UPDATE video_project SET video_format = 'long' WHERE title = 'The station that fell on Australia';
