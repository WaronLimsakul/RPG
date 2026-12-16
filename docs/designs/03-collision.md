I'm not sure how they do it in game, but collision using pure physics (force -> acceleration -> velocity -> position) 
looks like a bad idea. The collision takes place very quickly with so big force that our frame time 
can't make it looks natural. So I'll try to play with momentum instead.

For ground, when object hit floor, I will try to take away its velocity and send it upward.
This can depeneds on its density in the future.


For object to object, we will need it to move horizontally first, so see designs 04.
