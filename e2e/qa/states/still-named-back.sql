-- What still-renamed did is undone: each still has the name its file has.

UPDATE board_still SET file = replace(file, 'renamed-', 'still-');
