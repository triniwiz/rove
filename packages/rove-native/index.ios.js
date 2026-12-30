import { createApi } from './common';

export { RoveError } from './common';
export const { call, request } = createApi({
  call: (text) => RoveBridge.answer(text),
  request: (text, done) => RoveBridge.requestDone(text, done),
});
