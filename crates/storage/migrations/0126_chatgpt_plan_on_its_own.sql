-- The ChatGPT plan (#571, ADR-0061): whether Bardo may use the plan while
-- it works on its own (a run ahead's later steps, a job resumed after a
-- restart, the background agent). The express consent OpenAI's terms ask
-- for background use: off until the user turns it on.
ALTER TABLE user_profile
    ADD COLUMN chatgpt_plan_on_its_own INTEGER NOT NULL DEFAULT 0;
