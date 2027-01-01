-- The ad with its brief confirmed, a script and its narration, and no plan.
-- Written by write.py.

UPDATE ad_brief SET confirmed_at = changed_at, script_kept_at = changed_at WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The lamp that makes your desk a set');

DELETE FROM scene_plan WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The lamp that makes your desk a set');
DELETE FROM narration WHERE project_id IN (SELECT id FROM video_project WHERE title = 'The lamp that makes your desk a set');
INSERT INTO script (project_id, profile_id, text, updated_at)
SELECT id, profile_id, 'Your desk at eleven at night feels like an office. Turn the ring of the Orbit Desk Lamp, and the light dims in one move. It has three light colors. It runs on USB-C and ships in two days. Get yours at the link.', created_at FROM video_project WHERE title = 'The lamp that makes your desk a set'
ON CONFLICT (project_id) DO UPDATE SET text = excluded.text, source_generation_id = NULL, pending_generation_id = NULL;
INSERT INTO narration (project_id, id, profile_id, text, source, voice_provider, voice_id, voice_name, stability, similarity,
    style, speed, billed_characters, model, audio_file, duration_ms, generated_at)
SELECT id, new_id(), profile_id, 'Your desk at eleven at night feels like an office. Turn the ring of the Orbit Desk Lamp, and the light dims in one move. It has three light colors. It runs on USB-C and ships in two days. Get yours at the link.', 'generated', 'elevenlabs', 'voice-archivist', 'Archivist', 50, 75, 0, 100,
    210, 'eleven_v4', keep(id, 'e2e/qa/cassettes/media/voice-moon.mp3', 'narration-state.mp3'), 17055, created_at
FROM video_project WHERE title = 'The lamp that makes your desk a set';
INSERT INTO narration_word (narration_id, position, text_start, text_end, start_ms, end_ms)
SELECT n.id, w.key, w.value ->> 0, w.value ->> 1, w.value ->> 2, w.value ->> 3
FROM narration n JOIN video_project v ON v.id = n.project_id, json_each('[[0,4,120,440],[5,9,480,800],[10,12,840,1070],[13,19,1110,1520],[20,22,1560,1790],[23,28,1830,2195],[29,34,2235,2600],[35,39,2640,2960],[40,42,3000,3230],[43,50,3270,3725],[51,55,4065,4385],[56,59,4425,4700],[60,64,4740,5060],[65,67,5100,5330],[68,71,5370,5645],[72,77,5685,6050],[78,82,6090,6410],[83,88,6450,6815],[89,92,6855,7130],[93,96,7170,7445],[97,102,7485,7850],[103,107,7890,8210],[108,110,8250,8480],[111,114,8520,8795],[115,120,8835,9200],[121,123,9540,9770],[124,127,9810,10085],[128,133,10125,10490],[134,139,10530,10895],[140,147,10935,11390],[148,150,11730,11960],[151,155,12000,12320],[156,158,12360,12590],[159,164,12630,12995],[165,168,13035,13310],[169,174,13350,13715],[175,177,13755,13985],[178,181,14025,14300],[182,187,14340,14705],[188,191,15045,15320],[192,197,15360,15725],[198,200,15765,15995],[201,204,16035,16310],[205,210,16350,16715]]') w WHERE v.title = 'The lamp that makes your desk a set';
