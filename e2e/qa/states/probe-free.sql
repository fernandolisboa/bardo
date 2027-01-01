-- The narrators, the products and the learned style belong to no project, so the channel of the probe can move to another one.
-- Written by write.py.

UPDATE persona SET owner_project_id = NULL;
UPDATE product SET owner_project_id = NULL;
UPDATE learned_style SET owner_project_id = NULL;
