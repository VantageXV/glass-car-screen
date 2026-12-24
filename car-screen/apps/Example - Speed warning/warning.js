// Works while the car screen is on, also when nothing of it shows.
car.ready.then(() => {
  let limit = car.load('limit', 80), on = car.load('on', true), over = false;

  // A panel is drawn by the car screen, so it fits every screen and every skin.
  car.panel({ rows: [
    { id: 'on', type: 'toggle', name: 'Warn me', note: 'With a chime, once each time', on, car: true },
    { id: 'limit', type: 'slider', name: 'From', min: 30, max: 200, step: 5, value: limit, unit: ' ' + car.speedUnit() },
  ] });
  car.on('changed', (row, value) => {
    if (row == 'on') on = value; else limit = value;
    car.save(row, value); tell();
  });

  // An item can be added to the sidebar (Settings > Sidebar) and the dash cluster (Settings > Screens > Customise).
  const tell = () => car.item({ id: 'limit', name: 'Speed warning', icon: 'gauge', text: on ? String(limit) : 'Off', tone: over ? 'red' : '' });
  tell();

  car.on('car', c => {
    const fast = !!c && on && car.speed(c.speed) > limit;
    if (fast == over) return;
    over = fast; tell();
    if (fast) car.say(`Over ${limit} ${car.speedUnit()}`, { chime: true });
  });
});
