// A fixed expression, with no user/model input interpolated into JavaScript.
(() => {
  const text = (node, limit) => (node?.innerText || "").trim().slice(0, limit);
  const root = document.querySelector("article, main, [role=main]") || document.body;
  const links = Array.from(document.querySelectorAll(
    "#b_results li.b_algo h2 a, .result:not(.result--ad) .result__a, #content_left .result h3 a, #content_left .c-container h3 a"
  )).slice(0, 16).map(a => {
    const card = a.closest("li.b_algo, .result, .c-container");
    return {
      title: text(a, 240) || (a.textContent || "").trim().slice(0, 240),
      url: a.href.slice(0, 4096),
      summary: text(card?.querySelector(".b_caption p, .result__snippet, [class*=abstract]") || card, 500),
    };
  });
  return {
    url: location.href,
    title: document.title.slice(0, 250),
    ready: document.readyState !== "loading",
    body: text(root, 16000),
    links,
  };
})()
