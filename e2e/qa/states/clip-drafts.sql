-- Two scenes on Seedance, drafts first; the draft of the second is ten days old.
UPDATE channel SET clip_drafts = 1 WHERE name = 'Space Archives';
UPDATE scene SET clip_provider = 'byteplus', clip_model = 'seedance-2-5/1080p' WHERE position IN (0, 1);
UPDATE scene_clip SET draft_handle = 'cgt-20261218120000-old0a', draft_model = 'byteplus:seedance-2-5/1080p', draft_final = 'finishes' WHERE position = 1;
UPDATE generation SET generated_at = generated_at - 1296000000 WHERE id = (SELECT generation_id FROM scene_clip WHERE position = 1);
