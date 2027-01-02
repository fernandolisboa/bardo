-- Two scenes drawn with a portrait, on models that take no reference with their clip.
UPDATE scene SET clip_provider = 'kling', clip_model = 'kling-3.0/1080p', image_references = 'person' || char(9) || 'scene-3.png' || char(9) || 'Captain Vega' WHERE position = 0;
UPDATE scene SET clip_provider = 'byteplus', clip_model = 'seedance-2-0/1080p', image_references = 'person' || char(9) || 'scene-3.png' || char(9) || 'Captain Vega' WHERE position = 1;
