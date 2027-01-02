-- Fourteen more channels in the project, more than a window shows; the one used last stays the showcase's.
-- Written by write.py.

CREATE TEMP TABLE copied AS SELECT * FROM channel WHERE name = 'Space Archives';
UPDATE copied SET id = new_id(), name = 'Signal room 01', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 02', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 03', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 04', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 05', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 06', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 07', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 08', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 09', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 10', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 11', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 12', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 13', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Signal room 14', updated_at = created_at;
INSERT INTO channel SELECT * FROM copied;
DROP TABLE copied;
