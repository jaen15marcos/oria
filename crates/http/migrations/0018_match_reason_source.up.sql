-- Whether a match's reason (or its "not a fit") came from the model. A reason written from
-- the facts while no model could be reached is a stand-in: the model is asked again for it
-- as soon as one answers. Rows already here count as stand-ins and are asked again once.
ALTER TABLE matches ADD COLUMN by_model boolean NOT NULL DEFAULT false;
