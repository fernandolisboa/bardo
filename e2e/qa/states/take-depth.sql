-- The video's take in Depth, on a model that takes it, its analysis done.
-- Written by write.py.

UPDATE capture_take SET mode = 'depth', take_provider = 'higgsfield', take_model = 'bytedance/seedance-2.5/video-edit';
INSERT INTO take_analysis (project_id, capture_id, position, part, revision, device, model, frames, no_face, several_faces, small_face, turned,
    mask_jumps, depth_far, depth_near, finished_at)
SELECT project_id, capture_id, position, 'depth', revision, 'gpu', 'state', frames, 0, 0, 0, 0, 0, 1000, 60000, finished_at FROM take_analysis WHERE part = 'face';
