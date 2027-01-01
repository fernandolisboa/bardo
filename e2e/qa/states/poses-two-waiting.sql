-- The captain's resting pose, which has mouths, was drawn again and waits beside the one that points.

CREATE TEMP TABLE again AS SELECT * FROM pose_sheet_picture WHERE pose = 'rest' AND mouth IS NULL AND state = 'kept';
UPDATE again SET id = new_id(), number = (SELECT MAX(number) + 1 FROM pose_sheet_picture), state = 'waiting', drawn_from = number;
INSERT INTO pose_sheet_picture SELECT * FROM again;
DROP TABLE again;
