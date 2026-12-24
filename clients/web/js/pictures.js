let fetched = fetchedFromTheServer;
let shown = shownFromTheServer;

export function fetchingPicturesWith(fetching) {
  fetched = fetching;
  shown = shownFetched;
}

export function pictureFetched(address) {
  return fetched(address);
}

export function shownIn(image, address) {
  return shown(image, address);
}

function fetchedFromTheServer(address) {
  return fetch(address, { credentials: "same-origin" }).then((answered) => {
    if (!answered.ok) {
      throw new Error(`the picture could not be fetched: ${answered.status}`);
    }

    return answered.blob();
  });
}

function shownFromTheServer(image, address) {
  image.setAttribute("src", address);

  return () => {};
}

function shownFetched(image, address) {
  image.removeAttribute("src");
  if (!address) {
    return () => {};
  }
  let gone = false;
  let source = null;
  fetched(address).then(
    (blob) => {
      if (!gone) {
        source = URL.createObjectURL(blob);
        image.setAttribute("src", source);
      }
    },
    () => gone || image.dispatchEvent(new Event("error")),
  );

  return () => {
    gone = true;
    if (source) {
      URL.revokeObjectURL(source);
    }
  };
}
