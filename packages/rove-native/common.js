export class RoveError extends Error {
  constructor(error) {
    super(error.message);
    this.name = 'RoveError';
    this.signedOut = error.signedOut;
    this.pinWanted = error.pinWanted;
    this.onlineEnded = error.onlineEnded;
  }
}

function read(answer) {
  const { ok, error } = JSON.parse(answer);
  if (error) {
    throw new RoveError(error);
  }
  return ok;
}

export function createApi(native) {
  return {
    call: (method, params) => read(native.call(JSON.stringify({ method, ...params }))),
    request: (method, params) =>
      new Promise((resolve, reject) => {
        native.request(JSON.stringify({ method, ...params }), (answer) => {
          try {
            resolve(read(answer));
          } catch (e) {
            reject(e);
          }
        });
      }),
  };
}
