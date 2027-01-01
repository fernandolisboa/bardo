-- World, Narrators and Products with four items each, where the showcase has one.
-- Written by write.py.

CREATE TEMP TABLE copied AS SELECT * FROM character WHERE name = 'Captain Vega';
UPDATE copied SET id = new_id(), name = 'Doctor Ames';
INSERT INTO character SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Radio operator';
INSERT INTO character SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'The cartographer';
INSERT INTO character SELECT * FROM copied;
DROP TABLE copied;

CREATE TEMP TABLE copied AS SELECT * FROM persona WHERE name = 'Archivist';
UPDATE copied SET id = new_id(), name = 'Night watch', owner_project_id = (SELECT id FROM project WHERE name = 'Archives');
INSERT INTO persona SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Old sailor', owner_project_id = (SELECT id FROM project WHERE name = 'Archives');
INSERT INTO persona SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Young engineer', owner_project_id = (SELECT id FROM project WHERE name = 'Archives');
INSERT INTO persona SELECT * FROM copied;
DROP TABLE copied;

CREATE TEMP TABLE copied AS SELECT * FROM product WHERE name = 'Orbit Desk Lamp';
UPDATE copied SET id = new_id(), name = 'Field notebook', owner_project_id = (SELECT id FROM project WHERE name = 'Archives');
INSERT INTO product SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Pocket radio', owner_project_id = (SELECT id FROM project WHERE name = 'Archives');
INSERT INTO product SELECT * FROM copied;
UPDATE copied SET id = new_id(), name = 'Star chart', owner_project_id = (SELECT id FROM project WHERE name = 'Archives');
INSERT INTO product SELECT * FROM copied;
DROP TABLE copied;
