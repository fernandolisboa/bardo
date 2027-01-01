-- The first four scenes are composed ones that wait for their clip.
UPDATE scene SET kind = 'composed', composition = '{"format":1,"design":"title","title":"' || replace(substr(text, 1, 24), '"', '') || '"}' WHERE position IN (0, 1, 2, 3) AND plan_id IN (SELECT plan_id FROM scene WHERE composed_file IS NOT NULL);
