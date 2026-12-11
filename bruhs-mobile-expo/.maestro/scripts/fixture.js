// Reads or changes the synthetic host's state through its /__fixture/state route.
// Maestro runs this on the computer, so the loopback address is the fixture itself.
//   STATE         optional JSON object to merge, e.g. '{"offline":true}' or '{"reset":true}'
//   FIXTURE_PORT  set by scripts/ui-test.mjs (default 18441)
// The counters land in output.fixture for assertTrue checks.
var port = typeof FIXTURE_PORT === 'undefined' ? '18441' : FIXTURE_PORT;
var url = 'http://127.0.0.1:' + port + '/__fixture/state';
var response =
  typeof STATE === 'undefined'
    ? http.get(url)
    : http.post(url, { headers: { 'Content-Type': 'application/json' }, body: STATE });
if (!response.ok) throw new Error('Fixture state request failed with HTTP ' + response.status);
var state = JSON.parse(response.body);
output.fixture = {
  nativeRequests: state.nativeRequests.length,
  nativeDispatches: state.nativeDispatches,
  taskRequests: state.taskRequests.length,
  mode: state.mode,
  permission: state.permission,
};
