-- The probe sells the lamp.
-- Written by write.py.

UPDATE video_project SET product_id = (SELECT id FROM product WHERE name = 'Orbit Desk Lamp' LIMIT 1) WHERE title = 'The probe that never came back';

INSERT INTO ad_brief (project_id, product_id, angle_id, offer, call_to_action, link, confirmed_at, changed_at, concept) SELECT (SELECT id FROM video_project WHERE title = 'The probe that never came back'), b.product_id, b.angle_id, b.offer, b.call_to_action, b.link, b.changed_at, b.changed_at, b.concept FROM ad_brief b JOIN video_project v ON v.id = b.project_id WHERE v.title = 'The lamp that makes your desk a set';
