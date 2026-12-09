//! Block protection.
//!
//! Lands: break, place, use-block and use-item. The flag sets per action are the
//! specification: fire adds LIGHTER plus FIRE_SPREAD or LAVA_FIRE, frosted ice
//! adds FROSTED_ICE_FORM, TNT breaking adds TNT.
//!
//! Placeholder: the masterplan's Wave-0 seam declares the file so lanes never
//! have to add a module declaration; the implementation lands in its lane.
