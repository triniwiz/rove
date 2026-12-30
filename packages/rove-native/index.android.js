import { createApi } from './common';

export { RoveError } from './common';
const Rove = org.nativescript.rove.Rove;
export const { call, request } = createApi({
  call: (text) => Rove.answer(text),
  request: (text, done) => Rove.request(text, new Rove.Callback({ onAnswer: done })),
});
