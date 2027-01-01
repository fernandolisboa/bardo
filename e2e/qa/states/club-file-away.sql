-- The recording of the club's meeting is not where it was.
UPDATE source_video SET path = replace(path, 'club-meeting-2026-11.mp4', 'before/club-meeting-2026-11.mp4') WHERE path LIKE '%club-meeting-2026-11.mp4';
