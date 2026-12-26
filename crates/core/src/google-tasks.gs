// Lets Smooth show, tick off and add your Google Tasks, the ones Google Calendar shows.
// It runs as you. Whoever has the address of the deployment can do what is written here and nothing else:
// read the tasks, tick them off, add new ones. To close it, delete the deployment.
//
// Needs the service "Tasks API" (Services, +).

function doGet() {
  return reply_(function () {});
}

function doPost(e) {
  return reply_(function () {
    var m = JSON.parse(e.postData.contents);
    if (m.do === 'tick') {
      Tasks.Tasks.patch(m.done ? { status: 'completed' } : { status: 'needsAction', completed: null }, m.list, m.id);
    } else if (m.do === 'add') {
      var seen = CacheService.getUserCache();
      m.items.forEach(function (t) {
        // Asked again because the answer got lost: once is enough.
        if (seen.get(t.key)) return;
        Tasks.Tasks.insert({ title: t.title, due: t.due + 'T00:00:00.000Z' }, '@default');
        seen.put(t.key, '1', 21600);
      });
    }
  });
}

function reply_(work) {
  var out;
  var lock = LockService.getUserLock();
  try {
    lock.waitLock(20000);
    work();
    out = { tasks: all_() };
  } catch (err) {
    out = { error: String((err && err.message) || err) };
  } finally {
    lock.releaseLock();
  }
  return ContentService.createTextOutput(JSON.stringify(out)).setMimeType(ContentService.MimeType.JSON);
}

function all_() {
  var today = new Date();
  today.setHours(0, 0, 0, 0);
  var tasks = [];
  lists_().forEach(function (l) {
    var add = function (more) {
      var page;
      do {
        more.maxResults = 100;
        more.pageToken = page;
        var r = Tasks.Tasks.list(l.id, more);
        (r.items || []).forEach(function (t) {
          if (t.title) tasks.push({ id: t.id, list: l.id, name: l.title, title: t.title, due: t.due || '', done: t.status === 'completed', link: t.webViewLink || '' });
        });
        page = r.nextPageToken;
      } while (page);
    };
    add({ showCompleted: false, showAssigned: true });
    add({ showCompleted: true, showHidden: true, showAssigned: true, completedMin: today.toISOString() });
  });
  // Both questions can find the same one.
  var seen = {};
  return tasks.filter(function (t) {
    return seen[t.id] ? false : (seen[t.id] = true);
  });
}

function lists_() {
  var all = [], page;
  do {
    var r = Tasks.Tasklists.list({ maxResults: 100, pageToken: page });
    all = all.concat(r.items || []);
    page = r.nextPageToken;
  } while (page);
  return all;
}
