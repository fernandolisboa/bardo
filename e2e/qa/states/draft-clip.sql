-- The clip of the probe's second scene is a draft in use, with its final still to make.
-- Written by write.py.

UPDATE scene_clip SET slot = 'current', draft_handle = 'cgt-draft', draft_model = 'byteplus:seedance-2-5/1080p', draft_final = 'finishes'
WHERE slot = 'pending' AND position = 1 AND plan_id IN (SELECT p.id FROM scene_plan p JOIN video_project v ON v.id = p.project_id WHERE v.title = 'The probe that never came back');
