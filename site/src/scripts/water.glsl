#version 300 es
precision highp float;

uniform vec2 resolution;
uniform float density;
uniform float time;
uniform float swell;
uniform vec4 islands[${islands.length}];
uniform float islandTurns[${islands.length}];
uniform int islandCount;
uniform vec4 shoreline;
uniform vec3 islndI;
uniform vec3 colors[6];
out vec4 color;

float random(vec2 p) {
  p = fract(p * vec2(.1031, .1030));
  p += dot(p, p.yx + 33.33);
  return fract((p.x + p.y) * p.y);
}

float noise(vec2 p) {
  vec2 cell = floor(p), f = fract(p);
  f = f * f * f * (f * (f * 6. - 15.) + 10.);
  return mix(mix(random(cell), random(cell + vec2(1, 0)), f.x), mix(random(cell + vec2(0, 1)), random(cell + 1.), f.x), f.y);
}

float segment(vec2 p, vec2 from, vec2 to) {
  p -= from;
  to -= from;
  return length(p - to * clamp(dot(p, to) / dot(to, to), 0., 1.));
}

float blend(float a, float b, float reach) {
  float h = max(reach - abs(a - b), 0.) / reach;
  return min(a, b) - h * h * reach * .25;
}

float inside(float distance) {
  return smoothstep(.6 / density, -.6 / density, distance);
}

void main() {
  vec2 p = vec2(gl_FragCoord.x, resolution.y - gl_FragCoord.y) / density;
  float land = 99., sand = 99., inner = 99., outer = 99.;

  for (int i = 0; i < islandCount; i++) {
    float size = islands[i].z, seed = islands[i].w, turn = islandTurns[i];
    if (size < 1.) continue;
    vec2 q = (p - islands[i].xy) / size;
    if (dot(q, q) > 5.) continue;
    q = mat2(cos(turn), -sin(turn), sin(turn), cos(turn)) * q;
    float angle = atan(q.y, q.x);
    vec2 corner = abs(q) - .275;
    float coast = length(max(corner, 0.)) + min(max(corner.x, corner.y), 0.) - .225;
    coast -= ${islandShape.wobble} * (sin(2. * angle + seed) + .8 * sin(3. * angle + seed * 2.3) + .3 * sin(5. * angle + seed * 4.1));
    coast -= smoothstep(${islandShape.sand}, .55, coast) * (.085 * sin(2. * angle + seed * 1.7) + .05 * sin(3. * angle - seed));
    float pace = .5 + .14 * fract(seed * 1.37);
    sand = min(sand, (coast - ${islandShape.sand}) * size);
    inner = min(inner, (coast - ${islandShape.near} - swell * (.03 * sin(time * pace + seed) + .012 * sin(time * pace * .6 + angle + seed))) * size);
    outer = min(outer, (coast - ${islandShape.far} - swell * (.05 * sin(time * pace - 1.1 + seed) + .018 * sin(time * pace * .7 - angle * 2. + seed))) * size);
  }

  float x = p.x + shoreline.w;
  float waterline = shoreline.x + shoreline.y * (15. * sin(x / 171. + 1.) + 7. * sin(x / 83. + 2.2) + 2.5 * sin(x / 37. + .6));
  float offshore = (p.y - waterline) * shoreline.y;
  float delay = islndI.z > 0. ? max(offshore, 0.) / 140. : 0.;
  float wave = 5. * sin(time * .46 + x / 420. - delay) + 2. * sin(time * .7 - x / 190. - delay);
  float farWave = 8. * sin(time * .46 - 1.1 + x / 420. - delay) + 3. * sin(time * .6 + x / 230. - delay);
  float shoreInner = offshore - shoreline.z * .44 - swell * wave;
  float shoreOuter = offshore - shoreline.z - swell * farWave;
  float shelf = 99.;
  sand = min(sand, offshore + swell * wave * .9);

  if (islndI.z > 0.) {
    float unit = islndI.z;
    float fine = noise(p / 31. + vec2(2., 7.)) - .5, medium = noise(p / 74. + 4.) - .5, broad = noise(p / 135. + vec2(8., 1.)) - .5;
    vec2 q = (p - islndI.xy) / unit + 50.;
    float stem = segment(q, vec2(${islndI.foot[0]}, ${islndI.foot[1]}), vec2(${islndI.neck[0]}, ${islndI.neck[1]})) * unit;
    float point = length(q - vec2(${islndI.dot[0]}, ${islndI.dot[1]})) * unit;
    float coast = min(stem, point) - (fine * 1.7 + medium * 1.8) * unit;
    float lap = swell * unit * tanh(wave / 9.);
    land = coast - ${islndI.land} * unit - fine * .5 * unit;
    sand = min(sand, coast - ${islndI.sand} * unit + lap * 1.1);
    shoreInner = blend(shoreInner, blend(stem, point, unit * 5.) - (${islndI.near} + medium * 7.) * unit - lap * 2.4, unit * 4.);
    float shoal = segment(p, islndI.xy + vec2(6., -10.) * unit, islndI.xy + vec2(${islndI.shoalTo[0]}, ${islndI.shoalTo[1]}) * unit) - ${islndI.shoalWidth} * unit;
    shoreOuter = blend(shoreOuter, blend(blend(stem, point, unit * 8.) - ${islndI.far} * unit, shoal, unit * 18.) - broad * 22. * unit - swell * unit * 4.5 * tanh(farWave / 13.), unit * 26.);
    shelf = shoreOuter - (26. + 34. * (noise(p / 210. + 5.) - .2)) * unit;
  }

  float tone;
  if (islndI.z > 0.) {
    tone = inside(shelf);
  } else {
    vec2 drift = p / vec2(820., 430.) + .35 * vec2(noise(p / 420. + time * .02), noise(p / 390. - time * .016 + 9.));
    float level = noise(drift + time * vec2(.007, .004)), soft = fwidth(level);
    tone = smoothstep(.56 - soft, .56 + soft, level);
  }

  vec3 c = mix(colors[0], colors[1], tone);
  c = mix(c, colors[2], inside(min(outer, shoreOuter)));
  c = mix(c, colors[3], inside(min(inner, shoreInner)));
  c = mix(c, colors[4], inside(sand));
  c = mix(c, colors[5], inside(land));
  color = vec4(c, 1);
}
