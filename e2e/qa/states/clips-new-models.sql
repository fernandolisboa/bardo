-- Two scenes on Seedance 2.6 Flash and one on Kling 4.0, each with a person as a reference.
UPDATE scene SET clip_provider = 'byteplus', clip_model = 'seedance-2-6-flash/1080p', image_references = 'person' || char(9) || 'scene-3.png' || char(9) || 'Captain Vega' WHERE position IN (0, 1);
UPDATE scene SET clip_provider = 'kling', clip_model = 'kling-4.0/720p', image_references = 'person' || char(9) || 'scene-3.png' || char(9) || 'Captain Vega' WHERE position = 3;
