(function () {
  const helper = require('./helper');
  helper();
  (function () {
    function helper() {}
    helper();
  })();
})();
