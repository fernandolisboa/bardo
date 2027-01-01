-- The fourth scene is drawn with a portrait and goes to Kling 4.0.
UPDATE scene SET clip_provider = 'kling', clip_model = 'kling-4.0/720p', image_references = 'person' || char(9) || 'scene-3.png' || char(9) || 'Captain Vega' WHERE position = 3;
