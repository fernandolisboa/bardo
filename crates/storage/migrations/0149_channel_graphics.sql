-- A channel's graphics on screen (#504, docs/spec/composed-scenes.md,
-- *Graphics*).

-- Whether the scene planner may propose composed scenes (read from #474).
-- Channels and loose videos made before this keep the plan they had: off.
-- A new channel is created with it on.
ALTER TABLE channel ADD COLUMN propose_composed INTEGER NOT NULL DEFAULT 0
    CHECK (propose_composed IN (0, 1));
ALTER TABLE video_settings ADD COLUMN propose_composed INTEGER NOT NULL DEFAULT 0
    CHECK (propose_composed IN (0, 1));

-- From now on a video keeps the graphics it was published or exported
-- with. One that already went out with a composed scene keeps the ones it
-- has today, its own settings' or its channel's: nobody could change them
-- before this.
INSERT INTO pinned_graphics (project_id, graphics)
SELECT video.id, COALESCE(own.graphics, channel.graphics)
FROM video_project AS video
LEFT JOIN video_settings AS own ON own.project_id = video.id
LEFT JOIN channel ON channel.id = video.channel_id
WHERE COALESCE(own.graphics, channel.graphics, '') <> ''
  AND (EXISTS (SELECT 1 FROM export WHERE export.project_id = video.id)
       OR EXISTS (SELECT 1 FROM ad_export WHERE ad_export.project_id = video.id)
       OR EXISTS (SELECT 1 FROM publication WHERE publication.project_id = video.id))
  AND EXISTS (SELECT 1 FROM scene_plan JOIN scene ON scene.plan_id = scene_plan.id
              WHERE scene_plan.project_id = video.id
                AND scene.kind = 'composed' AND scene.composed_file IS NOT NULL)
  AND NOT EXISTS (SELECT 1 FROM pinned_graphics WHERE pinned_graphics.project_id = video.id);

-- The graphics a file's composed scenes were made in: what its video keeps
-- once the file is out. The files made before this were made in those of
-- today, for the same reason.
ALTER TABLE render ADD COLUMN graphics TEXT;
UPDATE render SET graphics = (
    SELECT COALESCE(pinned.graphics, own.graphics, channel.graphics)
    FROM video_project AS video
    LEFT JOIN pinned_graphics AS pinned ON pinned.project_id = video.id
    LEFT JOIN video_settings AS own ON own.project_id = video.id
    LEFT JOIN channel ON channel.id = video.channel_id
    WHERE video.id = render.project_id)
WHERE EXISTS (SELECT 1 FROM scene_plan JOIN scene ON scene.plan_id = scene_plan.id
              WHERE scene_plan.project_id = render.project_id
                AND scene.kind = 'composed' AND scene.composed_file IS NOT NULL);
