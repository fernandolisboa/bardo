-- The first still of each reference video's board has another name in its folder, as after a rename in Explorer.

UPDATE board_still SET file = replace(file, 'still-', 'renamed-') WHERE at_ms = (SELECT MIN(at_ms) FROM board_still b WHERE b.video_id = board_still.video_id);
