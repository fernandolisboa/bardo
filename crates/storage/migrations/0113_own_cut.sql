-- A video's own cut settings (#390, docs/spec/learned-styles.md *Suggested
-- settings*): the caption style and highlight, the transition and the
-- motion a video holds instead of its channel's, written when the user
-- applies a learned style's suggestions to it. NULL follows the channel
-- (or what a loose video holds). A transition's kind and length, and a
-- motion's pattern and strength, are set together or not at all. Codes
-- are checked by the domain, as the channel's are.

ALTER TABLE video_project ADD COLUMN own_caption_style TEXT;
ALTER TABLE video_project ADD COLUMN own_caption_highlight TEXT;
ALTER TABLE video_project ADD COLUMN own_transition TEXT;
ALTER TABLE video_project ADD COLUMN own_transition_frames INTEGER
    CHECK (own_transition_frames IS NULL OR own_transition_frames > 0);
ALTER TABLE video_project ADD COLUMN own_motion TEXT;
ALTER TABLE video_project ADD COLUMN own_motion_strength TEXT;
