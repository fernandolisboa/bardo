-- A confirmed dossier, drafts first, and four scenes on Seedance with no clip.
UPDATE channel SET clip_drafts = 1 WHERE name = 'Space Archives';
UPDATE scene SET clip_provider = 'byteplus', clip_model = 'seedance-2-5/1080p', pending_file = NULL, pending_generation_id = NULL WHERE position < 4;
DELETE FROM scene_clip;
DELETE FROM capture;
UPDATE dossier_entry SET state = 'confirmed';
