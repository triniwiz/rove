import { createApi } from './common';

export { RoveError } from './common';
// Xbox runs the Windows build of the app.
export const { call, request } = createApi(__non_webpack_require__('system_lib://rove.node'));
