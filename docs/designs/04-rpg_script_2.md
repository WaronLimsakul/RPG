I want object to be able to have initial speed.
Thus, we need script for that, maybe something like

```
# declare normally
let x = ball at (1,2) mass 10 radius 2;

# set up object's speed on x-y axis
x speed (1, -1);
```
I say we separate its speed and other attribute because the speed is optional.
