"use strict";

// Each attachment is tied to one authenticated profile and worker instance.
// A late packet or timer can never switch or populate a different avatar.
function createController(command, notice) {
  /* SVGs inlined for the offline controller from assets/tabler-icons.
   * MIT License
   *
   * Copyright (c) 2020-2026 Paweł Kuna
   *
   * Permission is hereby granted, free of charge, to any person obtaining a copy
   * of this software and associated documentation files (the "Software"), to deal
   * in the Software without restriction, including without limitation the rights
   * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
   * copies of the Software, and to permit persons to whom the Software is
   * furnished to do so, subject to the following conditions:
   *
   * The above copyright notice and this permission notice shall be included in all
   * copies or substantial portions of the Software.
   *
   * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
   * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
   * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
   * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
   * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
   * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
   * SOFTWARE.
   */
  const art = {
    "adjustments-horizontal-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-adjustments-horizontal" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M17 15c1.306 0 2.418 .835 2.83 2h.17a1 1 0 0 1 0 2h-.171a3.001 3.001 0 0 1 -5.658 0h-10.171a1 1 0 0 1 0 -2h10.173c.41 -1.165 1.52 -2 2.827 -2m-9 -6c1.306 0 2.418 .835 2.83 2h9.17a1 1 0 0 1 0 2h-9.171a3.001 3.001 0 0 1 -5.658 0h-1.171a1 1 0 0 1 0 -2h1.173c.41 -1.165 1.52 -2 2.827 -2m6 -6c1.306 0 2.418 .835 2.83 2h3.17a1 1 0 0 1 0 2h-3.171a3.001 3.001 0 0 1 -5.658 0h-7.171a1 1 0 1 1 0 -2h7.173c.41 -1.165 1.52 -2 2.827 -2" /> </svg>',
    "arrow-left":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-arrow-left" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M5 12l14 0" /> <path d="M5 12l6 6" /> <path d="M5 12l6 -6" /> </svg>',
    "arrow-right":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-arrow-right" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M5 12l14 0" /> <path d="M13 18l6 -6" /> <path d="M13 6l6 6" /> </svg>',
    "arrow-up":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-arrow-up" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 5l0 14" /> <path d="M18 11l-6 -6" /> <path d="M6 11l6 -6" /> </svg>',
    "arrows-sort":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-arrows-sort" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M3 9l4 -4l4 4m-4 -4v14" /> <path d="M21 15l-4 4l-4 -4m4 4v-14" /> </svg>',
    "article-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-article" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M19 3a3 3 0 0 1 2.995 2.824l.005 .176v12a3 3 0 0 1 -2.824 2.995l-.176 .005h-14a3 3 0 0 1 -2.995 -2.824l-.005 -.176v-12a3 3 0 0 1 2.824 -2.995l.176 -.005h14zm-2 12h-10l-.117 .007a1 1 0 0 0 0 1.986l.117 .007h10l.117 -.007a1 1 0 0 0 0 -1.986l-.117 -.007zm0 -4h-10l-.117 .007a1 1 0 0 0 0 1.986l.117 .007h10l.117 -.007a1 1 0 0 0 0 -1.986l-.117 -.007zm0 -4h-10l-.117 .007a1 1 0 0 0 0 1.986l.117 .007h10l.117 -.007a1 1 0 0 0 0 -1.986l-.117 -.007z" /> </svg>',
    "bookmark-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-bookmark" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M14 2a5 5 0 0 1 5 5v14a1 1 0 0 1 -1.555 .832l-5.445 -3.63l-5.444 3.63a1 1 0 0 1 -1.55 -.72l-.006 -.112v-14a5 5 0 0 1 5 -5h4z" /> </svg>',
    box: '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-box" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 3l8 4.5l0 9l-8 4.5l-8 -4.5l0 -9l8 -4.5" /> <path d="M12 12l8 -4.5" /> <path d="M12 12l0 9" /> <path d="M12 12l-8 -4.5" /> </svg>',
    "briefcase-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-briefcase" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M22 13.478v4.522a3 3 0 0 1 -3 3h-14a3 3 0 0 1 -3 -3v-4.522l.553 .277a20.999 20.999 0 0 0 18.897 -.002l.55 -.275zm-8 -11.478a3 3 0 0 1 3 3v1h2a3 3 0 0 1 3 3v2.242l-1.447 .724a19.002 19.002 0 0 1 -16.726 .186l-.647 -.32l-1.18 -.59v-2.242a3 3 0 0 1 3 -3h2v-1a3 3 0 0 1 3 -3h4zm-2 8a1 1 0 0 0 -1 1a1 1 0 1 0 2 .01c0 -.562 -.448 -1.01 -1 -1.01zm2 -6h-4a1 1 0 0 0 -1 1v1h6v-1a1 1 0 0 0 -1 -1z" /> </svg>',
    "calendar-event-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-calendar-event" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M16 2a1 1 0 0 1 .993 .883l.007 .117v1h1a3 3 0 0 1 2.995 2.824l.005 .176v12a3 3 0 0 1 -2.824 2.995l-.176 .005h-12a3 3 0 0 1 -2.995 -2.824l-.005 -.176v-12a3 3 0 0 1 2.824 -2.995l.176 -.005h1v-1a1 1 0 0 1 1.993 -.117l.007 .117v1h6v-1a1 1 0 0 1 1 -1m3 8h-14v8.625c0 .705 .386 1.286 .883 1.366l.117 .009h12c.513 0 .936 -.53 .993 -1.215l.007 -.16zm-9 4a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-2a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1z" /> </svg>',
    "camera-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-camera" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M15 3a2 2 0 0 1 1.995 1.85l.005 .15a1 1 0 0 0 .883 .993l.117 .007h1a3 3 0 0 1 2.995 2.824l.005 .176v9a3 3 0 0 1 -2.824 2.995l-.176 .005h-14a3 3 0 0 1 -2.995 -2.824l-.005 -.176v-9a3 3 0 0 1 2.824 -2.995l.176 -.005h1a1 1 0 0 0 1 -1a2 2 0 0 1 1.85 -1.995l.15 -.005h6zm-3 7a3 3 0 0 0 -2.985 2.698l-.011 .152l-.004 .15l.004 .15a3 3 0 1 0 2.996 -3.15z" /> </svg>',
    "chevron-left":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-chevron-left" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M15 6l-6 6l6 6" /> </svg>',
    "chevron-right":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-chevron-right" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M9 6l6 6l-6 6" /> </svg>',
    code: '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-code" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M7 8l-4 4l4 4" /> <path d="M17 8l4 4l-4 4" /> <path d="M14 4l-4 16" /> </svg>',
    "columns-3-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-columns-3" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M4 2h2a1 1 0 0 1 1 1v18a1 1 0 0 1 -1 1h-2a2 2 0 0 1 -2 -2v-16a2 2 0 0 1 2 -2" /> <path d="M9 3a1 1 0 0 1 1 -1h4a1 1 0 0 1 1 1v18a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1z" /> <path d="M18 2h2a2 2 0 0 1 2 2v16a2 2 0 0 1 -2 2h-2a1 1 0 0 1 -1 -1v-18a1 1 0 0 1 1 -1" /> </svg>',
    "compass-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-compass" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M17 3.34a10 10 0 1 1 -15 8.66l.005 -.324a10 10 0 0 1 14.995 -8.336zm-5 14.66a1 1 0 1 0 0 2a1 1 0 0 0 0 -2m3.684 -10.949l-6 2a1 1 0 0 0 -.633 .633l-2.007 6.026l-.023 .086l-.017 .113l-.004 .068v.044l.009 .111l.012 .07l.04 .144l.045 .1l.054 .095l.064 .09l.069 .075l.084 .074l.098 .07l.1 .054l.078 .033l.105 .033l.109 .02l.043 .005l.068 .004h.044l.111 -.009l.07 -.012l.02 -.006l.019 -.002l.074 -.022l6 -2a1 1 0 0 0 .633 -.633l2 -6a1 1 0 0 0 -1.265 -1.265zm-1.265 2.529l-1.21 3.629l-3.629 1.21l1.21 -3.629l3.629 -1.21zm-9.419 1.42a1 1 0 1 0 0 2a1 1 0 0 0 0 -2m14 0a1 1 0 1 0 0 2a1 1 0 0 0 0 -2m-7 -7a1 1 0 1 0 0 2a1 1 0 0 0 0 -2" /> </svg>',
    "copy-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-copy" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M20.926 7.074a3.67 3.67 0 0 1 1.074 2.593v8.666a3.667 3.667 0 0 1 -3.667 3.667h-8.666a3.667 3.667 0 0 1 -3.667 -3.667v-8.666q 0 -.053 .005 -.102a3.66 3.66 0 0 1 3.662 -3.565h8.666c.973 0 1.905 .386 2.593 1.074" /> <path d="M17.374 3.514a1 1 0 1 1 -1.748 .972c-.221 -.398 -.342 -.486 -.626 -.486h-10c-.548 0 -1 .452 -1 1v9.998c0 .36 .194 .692 .507 .87a1 1 0 1 1 -.99 1.738a3 3 0 0 1 -1.517 -2.606v-10c0 -1.652 1.348 -3 3 -3h10c1.094 0 1.828 .533 2.374 1.514" /> </svg>',
    "current-location-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-current-location" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 1a1 1 0 0 1 1 1v1.055a9.004 9.004 0 0 1 7.946 7.945h1.054a1 1 0 0 1 0 2h-1.055a9.004 9.004 0 0 1 -7.944 7.945l-.001 1.055a1 1 0 0 1 -2 0v-1.055a9.004 9.004 0 0 1 -7.945 -7.944l-1.055 -.001a1 1 0 0 1 0 -2h1.055a9.004 9.004 0 0 1 7.945 -7.945v-1.055a1 1 0 0 1 1 -1m0 4a7 7 0 1 0 0 14a7 7 0 0 0 0 -14m0 3a4 4 0 1 1 -4 4l.005 -.2a4 4 0 0 1 3.995 -3.8" /> </svg>',
    dots: '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-dots" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M4 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M18 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> </svg>',
    "file-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-file" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 2l.117 .007a1 1 0 0 1 .876 .876l.007 .117v4l.005 .15a2 2 0 0 0 1.838 1.844l.157 .006h4l.117 .007a1 1 0 0 1 .876 .876l.007 .117v9a3 3 0 0 1 -2.824 2.995l-.176 .005h-10a3 3 0 0 1 -2.995 -2.824l-.005 -.176v-14a3 3 0 0 1 2.824 -2.995l.176 -.005h5z" /> <path d="M19 7h-4l-.001 -4.001z" /> </svg>',
    "file-text-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-file-text" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 2l.117 .007a1 1 0 0 1 .876 .876l.007 .117v4l.005 .15a2 2 0 0 0 1.838 1.844l.157 .006h4l.117 .007a1 1 0 0 1 .876 .876l.007 .117v9a3 3 0 0 1 -2.824 2.995l-.176 .005h-10a3 3 0 0 1 -2.995 -2.824l-.005 -.176v-14a3 3 0 0 1 2.824 -2.995l.176 -.005zm3 14h-6a1 1 0 0 0 0 2h6a1 1 0 0 0 0 -2m0 -4h-6a1 1 0 0 0 0 2h6a1 1 0 0 0 0 -2m-5 -4h-1a1 1 0 1 0 0 2h1a1 1 0 0 0 0 -2" /> <path d="M19 7h-4l-.001 -4.001z" /> </svg>',
    "filters-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-filters" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M19.396 11.056a6 6 0 0 1 -5.647 10.506q .206 -.21 .396 -.44a8 8 0 0 0 1.789 -6.155a8.02 8.02 0 0 0 3.462 -3.911" /> <path d="M4.609 11.051a7.99 7.99 0 0 0 9.386 4.698a6 6 0 1 1 -9.534 -4.594z" /> <path d="M12 2a6 6 0 1 1 -6 6l.004 -.225a6 6 0 0 1 5.996 -5.775" /> </svg>',
    "focus-centered":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-focus-centered" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M11 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M4 8v-2a2 2 0 0 1 2 -2h2" /> <path d="M4 16v2a2 2 0 0 0 2 2h2" /> <path d="M16 4h2a2 2 0 0 1 2 2v2" /> <path d="M16 20h2a2 2 0 0 0 2 -2v-2" /> </svg>',
    "folder-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-folder" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M9 3a1 1 0 0 1 .608 .206l.1 .087l2.706 2.707h6.586a3 3 0 0 1 2.995 2.824l.005 .176v8a3 3 0 0 1 -2.824 2.995l-.176 .005h-14a3 3 0 0 1 -2.995 -2.824l-.005 -.176v-11a3 3 0 0 1 2.824 -2.995l.176 -.005h4z" /> </svg>',
    "globe-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-globe" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M11 4a5 5 0 1 1 -4.995 5.217l-.005 -.217l.005 -.217a5 5 0 0 1 4.995 -4.783z" /> <path d="M14.133 1.502a1 1 0 0 1 1.365 -.369a9.015 9.015 0 1 1 -10.404 14.622a1 1 0 1 1 1.312 -1.51a7.015 7.015 0 1 0 8.096 -11.378a1 1 0 0 1 -.369 -1.365z" /> <path d="M11 16a1 1 0 0 1 .993 .883l.007 .117v4a1 1 0 0 1 -1.993 .117l-.007 -.117v-4a1 1 0 0 1 1 -1z" /> <path d="M15 20a1 1 0 0 1 .117 1.993l-.117 .007h-8a1 1 0 0 1 -.117 -1.993l.117 -.007h8z" /> </svg>',
    "hand-stop":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-hand-stop" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M8 13v-7.5a1.5 1.5 0 0 1 3 0v6.5" /> <path d="M11 5.5v-2a1.5 1.5 0 1 1 3 0v8.5" /> <path d="M14 5.5a1.5 1.5 0 0 1 3 0v6.5" /> <path d="M17 7.5a1.5 1.5 0 0 1 3 0v8.5a6 6 0 0 1 -6 6h-2h.208a6 6 0 0 1 -5.012 -2.7a69.74 69.74 0 0 1 -.196 -.3c-.312 -.479 -1.407 -2.388 -3.286 -5.728a1.5 1.5 0 0 1 .536 -2.022a1.867 1.867 0 0 1 2.28 .28l1.47 1.47" /> </svg>',
    "home-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-home" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12.707 2.293l9 9c.63 .63 .184 1.707 -.707 1.707h-1v6a3 3 0 0 1 -3 3h-1v-7a3 3 0 0 0 -2.824 -2.995l-.176 -.005h-2a3 3 0 0 0 -3 3v7h-1a3 3 0 0 1 -3 -3v-6h-1c-.89 0 -1.337 -1.077 -.707 -1.707l9 -9a1 1 0 0 1 1.414 0m.293 11.707a1 1 0 0 1 1 1v7h-4v-7a1 1 0 0 1 .883 -.993l.117 -.007z" /> </svg>',
    "layout-board-split-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-layout-board-split" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M5 3h5a1 1 0 0 1 1 1v6a1 1 0 0 1 -1 1h-6a1 1 0 0 1 -1 -1v-5a2 2 0 0 1 2 -2" /> <path d="M14 3h5a2 2 0 0 1 2 2v2a1 1 0 0 1 -1 1h-6a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1 -1" /> <path d="M13 11a1 1 0 0 1 1 -1h6a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-6a1 1 0 0 1 -1 -1z" /> <path d="M14 16h6a1 1 0 0 1 1 1v2a2 2 0 0 1 -2 2h-5a1 1 0 0 1 -1 -1v-3a1 1 0 0 1 1 -1" /> <path d="M4 13h6a1 1 0 0 1 1 1v6a1 1 0 0 1 -1 1h-5a2 2 0 0 1 -2 -2v-5a1 1 0 0 1 1 -1" /> </svg>',
    "layout-cards-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-layout-cards" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M8 3a3 3 0 0 1 3 3v12a3 3 0 0 1 -3 3h-2a3 3 0 0 1 -3 -3v-12a3 3 0 0 1 3 -3z" /> <path d="M18 3a3 3 0 0 1 3 3v6a3 3 0 0 1 -3 3h-2a3 3 0 0 1 -3 -3v-6a3 3 0 0 1 3 -3z" /> </svg>',
    "layout-grid-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-layout-grid" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M9 3a2 2 0 0 1 2 2v4a2 2 0 0 1 -2 2h-4a2 2 0 0 1 -2 -2v-4a2 2 0 0 1 2 -2z" /> <path d="M19 3a2 2 0 0 1 2 2v4a2 2 0 0 1 -2 2h-4a2 2 0 0 1 -2 -2v-4a2 2 0 0 1 2 -2z" /> <path d="M9 13a2 2 0 0 1 2 2v4a2 2 0 0 1 -2 2h-4a2 2 0 0 1 -2 -2v-4a2 2 0 0 1 2 -2z" /> <path d="M19 13a2 2 0 0 1 2 2v4a2 2 0 0 1 -2 2h-4a2 2 0 0 1 -2 -2v-4a2 2 0 0 1 2 -2z" /> </svg>',
    "layout-sidebar-right-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-layout-sidebar-right" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M6 21a3 3 0 0 1 -3 -3v-12a3 3 0 0 1 3 -3h12a3 3 0 0 1 3 3v12a3 3 0 0 1 -3 3zm8 -16h-8a1 1 0 0 0 -1 1v12a1 1 0 0 0 1 1h8z" /> </svg>',
    link: '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-link" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M9 15l6 -6" /> <path d="M11 6l.463 -.536a5 5 0 0 1 7.071 7.072l-.534 .464" /> <path d="M13 18l-.397 .534a5.068 5.068 0 0 1 -7.127 0a4.972 4.972 0 0 1 0 -7.071l.524 -.463" /> </svg>',
    "list-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-list" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M21 6a1 1 0 0 1 -1 1h-10a1 1 0 1 1 0 -2h10a1 1 0 0 1 1 1" /> <path d="M21 12a1 1 0 0 1 -1 1h-10a1 1 0 0 1 0 -2h10a1 1 0 0 1 1 1" /> <path d="M21 18a1 1 0 0 1 -1 1h-10a1 1 0 0 1 0 -2h10a1 1 0 0 1 1 1" /> <path d="M7 5.995v.02c0 1.099 -.895 1.99 -2 1.99s-2 -.891 -2 -1.99v-.02c0 -1.099 .895 -1.99 2 -1.99s2 .891 2 1.99" /> <path d="M7 11.995v.02c0 1.099 -.895 1.99 -2 1.99s-2 -.891 -2 -1.99v-.02c0 -1.099 .895 -1.99 2 -1.99s2 .891 2 1.99" /> <path d="M7 17.995v.02c0 1.099 -.895 1.99 -2 1.99s-2 -.891 -2 -1.99v-.02c0 -1.099 .895 -1.99 2 -1.99s2 .891 2 1.99" /> </svg>',
    "location-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-location" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M20.891 2.006l.106 -.006l.13 .008l.09 .016l.123 .035l.107 .046l.1 .057l.09 .067l.082 .075l.052 .059l.082 .116l.052 .096c.047 .1 .077 .206 .09 .316l.005 .106c0 .075 -.008 .149 -.024 .22l-.035 .123l-6.532 18.077a1.55 1.55 0 0 1 -1.409 .903a1.547 1.547 0 0 1 -1.329 -.747l-.065 -.127l-3.352 -6.702l-6.67 -3.336a1.55 1.55 0 0 1 -.898 -1.259l-.006 -.149c0 -.56 .301 -1.072 .841 -1.37l.14 -.07l18.017 -6.506l.106 -.03l.108 -.018z" /> </svg>',
    map: '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-map" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M3 7l6 -3l6 3l6 -3v13l-6 3l-6 -3l-6 3v-13" /> <path d="M9 4v13" /> <path d="M15 7v13" /> </svg>',
    "map-pin-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-map-pin" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M18.364 4.636a9 9 0 0 1 .203 12.519l-.203 .21l-4.243 4.242a3 3 0 0 1 -4.097 .135l-.144 -.135l-4.244 -4.243a9 9 0 0 1 12.728 -12.728zm-6.364 3.364a3 3 0 1 0 0 6a3 3 0 0 0 0 -6" /> </svg>',
    minus:
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-minus" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M5 12l14 0" /> </svg>',
    "palette-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-palette" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 2c5.498 0 10 4.002 10 9c0 1.351 -.6 2.64 -1.654 3.576c-1.03 .914 -2.412 1.424 -3.846 1.424h-2.516a1 1 0 0 0 -.5 1.875a1 1 0 0 1 .194 .14a2.3 2.3 0 0 1 -1.597 3.99l-.156 -.009l.068 .004l-.273 -.004c-5.3 -.146 -9.57 -4.416 -9.716 -9.716l-.004 -.28c0 -5.523 4.477 -10 10 -10m-3.5 6.5a2 2 0 0 0 -1.995 1.85l-.005 .15a2 2 0 1 0 2 -2m8 0a2 2 0 0 0 -1.995 1.85l-.005 .15a2 2 0 1 0 2 -2m-4 -3a2 2 0 0 0 -1.995 1.85l-.005 .15a2 2 0 1 0 2 -2" /> </svg>',
    "photo-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-photo" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M8.813 11.612c.457 -.38 .918 -.38 1.386 .011l.108 .098l4.986 4.986l.094 .083a1 1 0 0 0 1.403 -1.403l-.083 -.094l-1.292 -1.293l.292 -.293l.106 -.095c.457 -.38 .918 -.38 1.386 .011l.108 .098l4.674 4.675a4 4 0 0 1 -3.775 3.599l-.206 .005h-12a4 4 0 0 1 -3.98 -3.603l6.687 -6.69l.106 -.095zm9.187 -9.612a4 4 0 0 1 3.995 3.8l.005 .2v9.585l-3.293 -3.292l-.15 -.137c-1.256 -1.095 -2.85 -1.097 -4.096 -.017l-.154 .14l-.307 .306l-2.293 -2.292l-.15 -.137c-1.256 -1.095 -2.85 -1.097 -4.096 -.017l-.154 .14l-5.307 5.306v-9.585a4 4 0 0 1 3.8 -3.995l.2 -.005h12zm-2.99 5l-.127 .007a1 1 0 0 0 0 1.986l.117 .007l.127 -.007a1 1 0 0 0 0 -1.986l-.117 -.007z" /> </svg>',
    "pin-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-pin" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M15.113 3.21l.094 .083l5.5 5.5a1 1 0 0 1 -1.175 1.59l-3.172 3.171l-1.424 3.797a1 1 0 0 1 -.158 .277l-.07 .08l-1.5 1.5a1 1 0 0 1 -1.32 .082l-.095 -.083l-2.793 -2.792l-3.793 3.792a1 1 0 0 1 -1.497 -1.32l.083 -.094l3.792 -3.793l-2.792 -2.793a1 1 0 0 1 -.083 -1.32l.083 -.094l1.5 -1.5a1 1 0 0 1 .258 -.187l.098 -.042l3.796 -1.425l3.171 -3.17a1 1 0 0 1 1.497 -1.26z" /> </svg>',
    plus: '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-plus" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 5l0 14" /> <path d="M5 12l14 0" /> </svg>',
    refresh:
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-refresh" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M20 11a8.1 8.1 0 0 0 -15.5 -2m-.5 -4v4h4" /> <path d="M4 13a8.1 8.1 0 0 0 15.5 2m.5 4v-4h-4" /> </svg>',
    route:
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-route" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M3 19a2 2 0 1 0 4 0a2 2 0 0 0 -4 0" /> <path d="M19 7a2 2 0 1 0 0 -4a2 2 0 0 0 0 4" /> <path d="M11 19h5.5a3.5 3.5 0 0 0 0 -7h-8a3.5 3.5 0 0 1 0 -7h4.5" /> </svg>',
    "search-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-search" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M14 3.072a8 8 0 0 1 2.32 11.834l5.387 5.387a1 1 0 0 1 -1.414 1.414l-5.388 -5.387a8 8 0 1 1 -.905 -13.249" /> </svg>',
    "shirt-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-shirt" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M14.883 3.007l.095 -.007l.112 .004l.113 .017l.113 .03l6 2a1 1 0 0 1 .677 .833l.007 .116v5a1 1 0 0 1 -.883 .993l-.117 .007h-2v7a2 2 0 0 1 -1.85 1.995l-.15 .005h-10a2 2 0 0 1 -1.995 -1.85l-.005 -.15v-7h-2a1 1 0 0 1 -.993 -.883l-.007 -.117v-5a1 1 0 0 1 .576 -.906l.108 -.043l6 -2a1 1 0 0 1 1.316 .949a2 2 0 0 0 3.995 .15l.009 -.24l.017 -.113l.037 -.134l.044 -.103l.05 -.092l.068 -.093l.069 -.08c.056 -.054 .113 -.1 .175 -.14l.096 -.053l.103 -.044l.108 -.032l.112 -.02z" /> </svg>',
    "star-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-star" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M8.243 7.34l-6.38 .925l-.113 .023a1 1 0 0 0 -.44 1.684l4.622 4.499l-1.09 6.355l-.013 .11a1 1 0 0 0 1.464 .944l5.706 -3l5.693 3l.1 .046a1 1 0 0 0 1.352 -1.1l-1.091 -6.355l4.624 -4.5l.078 -.085a1 1 0 0 0 -.633 -1.62l-6.38 -.926l-2.852 -5.78a1 1 0 0 0 -1.794 0l-2.853 5.78z" /> </svg>',
    "stack-2-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-stack-2" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M20.894 15.553a1 1 0 0 1 -.447 1.341l-8 4a1 1 0 0 1 -.894 0l-8 -4a1 1 0 0 1 .894 -1.788l7.553 3.774l7.554 -3.775a1 1 0 0 1 1.341 .447m0 -4a1 1 0 0 1 -.447 1.341l-8 4a1 1 0 0 1 -.894 0l-8 -4a1 1 0 0 1 .894 -1.788l7.552 3.775l7.554 -3.775a1 1 0 0 1 1.341 .447m-8.887 -8.552q .056 0 .111 .007l.111 .02l.086 .024l.012 .006l.012 .002l.029 .014l.05 .019l.016 .009l.012 .005l8 4a1 1 0 0 1 0 1.788l-8 4a1 1 0 0 1 -.894 0l-8 -4a1 1 0 0 1 0 -1.788l8 -4l.011 -.005l.018 -.01l.078 -.032l.011 -.002l.013 -.006l.086 -.024l.11 -.02l.056 -.005z" /> </svg>',
    "tag-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-tag" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M11.172 2a3 3 0 0 1 2.121 .879l7.71 7.71a3.41 3.41 0 0 1 0 4.822l-5.592 5.592a3.41 3.41 0 0 1 -4.822 0l-7.71 -7.71a3 3 0 0 1 -.879 -2.121v-5.172a4 4 0 0 1 4 -4zm-3.672 3.5a2 2 0 0 0 -1.995 1.85l-.005 .15a2 2 0 1 0 2 -2" /> </svg>',
    "user-filled":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="currentColor" class="icon icon-tabler icons-tabler-filled icon-tabler-user" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 2a5 5 0 1 1 -5 5l.005 -.217a5 5 0 0 1 4.995 -4.783z" /> <path d="M14 14a5 5 0 0 1 5 5v1a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-1a5 5 0 0 1 5 -5h4z" /> </svg>',
    "users-group":
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-users-group" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M10 13a2 2 0 1 0 4 0a2 2 0 0 0 -4 0" /> <path d="M8 21v-1a2 2 0 0 1 2 -2h4a2 2 0 0 1 2 2v1" /> <path d="M15 5a2 2 0 1 0 4 0a2 2 0 0 0 -4 0" /> <path d="M17 10h2a2 2 0 0 1 2 2v1" /> <path d="M5 5a2 2 0 1 0 4 0a2 2 0 0 0 -4 0" /> <path d="M3 13v-1a2 2 0 0 1 2 -2h2" /> </svg>',
    volume:
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-volume" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M15 8a5 5 0 0 1 0 8" /> <path d="M17.7 5a9 9 0 0 1 0 14" /> <path d="M6 15h-2a1 1 0 0 1 -1 -1v-4a1 1 0 0 1 1 -1h2l3.5 -4.5a.8 .8 0 0 1 1.5 .5v14a.8 .8 0 0 1 -1.5 .5l-3.5 -4.5" /> </svg>',
    walk: '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-walk" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M12 4a1 1 0 1 0 2 0a1 1 0 1 0 -2 0" /> <path d="M7 21l3 -4" /> <path d="M16 21l-2 -4l-3 -3l1 -6" /> <path d="M6 12l2 -3l4 -1l3 3l3 1" /> </svg>',
    world:
      '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-world" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M3 12a9 9 0 1 0 18 0a9 9 0 0 0 -18 0" /> <path d="M3.6 9h16.8" /> <path d="M3.6 15h16.8" /> <path d="M11.5 3a17 17 0 0 0 0 18" /> <path d="M12.5 3a17 17 0 0 1 0 18" /> </svg>',
    x: '<svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="icon icon-tabler icons-tabler-outline icon-tabler-x" > <path stroke="none" d="M0 0h24v24H0z" fill="none" /> <path d="M18 6l-12 12" /> <path d="M6 6l12 12" /> </svg>',
  };
  const byId = (id) => document.getElementById(id);
  const map = byId("map"),
    inventory = byId("inventory"),
    travel = byId("travelControls");
  const label = (tag, text, cls = "") => {
    const el = document.createElement(tag);
    el.textContent = text;
    el.className = cls;
    return el;
  };
  const button = (text, run) => {
    const b = label("button", text);
    b.type = "button";
    b.onclick = run;
    return b;
  };

  // Every open floater owns one outstanding operation. A map refresh must
  // not invalidate the inventory response or the directory's next page.
  let visible = new Set(),
    scope = "",
    status;
  const operations = new Map();
  function cancel(name) {
    clearTimeout(operations.get(name)?.timer);
    if (name === "search") cancel("location");
    if (name === "folders") endInvDrag();
    if (name === "area") closeAreaMenu();
    operations.delete(name);
  }
  function begin(name) {
    cancel(name);
    const token = { name };
    operations.set(name, token);
    return token;
  }
  function active(token) {
    return (
      operations.get(token.name) === token &&
      scope &&
      visible.has(token.name === "location" ? "search" : token.name) &&
      !document.hidden
    );
  }
  function attach(name, refresh) {
    if (!scope || document.hidden) return;
    switch (name) {
      case "minimap":
        loadMini();
        break;
      case "map":
        if (refresh && selected) details.hidden = false;
        openMap();
        break;
      case "folders":
        openInventory(inventoryPath, inventoryOffset, refresh);
        break;
      case "area":
        loadArea(false);
        break;
      case "experiences":
        loadExperiences(false);
        break;
      case "search":
        loadDirectoryOptions();
        if (lastSearch && pendingDirectory) runDirectory(lastSearch.offset);
        break;
    }
  }
  function update(next, key, state) {
    const changed = scope !== key;
    const open = new Set(typeof next === "string" ? [next] : next);
    for (const name of visible)
      if (changed || !open.has(name)) {
        cancel(name);
        if (name === "map") clearTiles();
        if (name === "minimap") clearMini();
      }
    if (changed) {
      resetMap();
      resetDiscovery();
      resetInventory();
    }
    const previous = visible;
    visible = open;
    const crossed =
      !changed &&
      validGrid(state?.grid) &&
      validGrid(status?.grid) &&
      !same(state.grid, status.grid);
    if (crossed) {
      // A crossing can complete between status polls without changing
      // instance. Only recenter a map that was following the avatar.
      if (followsAvatar && !query && same(center, status.grid)) {
        center = null;
        select(null);
        followHere = true;
      }
      previous.delete("map");
      previous.delete("area");
    }
    if (
      visible.has("minimap") &&
      (crossed || state?.region !== status?.region)
    ) {
      cancel("minimap");
      clearMini();
      previous.delete("minimap");
    }
    scope = key;
    status = state;
    if (changed) restoreMapPrefs();
    if (changed || crossed || !open.has("map")) {
      clearTimeout(placeDebounce);
      placesEpoch++;
      if (changed || crossed) mapCatalog = null;
      resetDrawer();
      if (!open.has("map")) mapSuggestions.replaceChildren();
    }
    if (changed || crossed || !(open.has("map") || open.has("minimap"))) {
      clearTimeout(mapRadarTimer);
      radarEpoch++;
      mapRadar = null;
      mapRadarTimer = 0;
      if (trackedPerson) select(null);
    }
    syncMapSources();
    if (changed || invProfile !== profileForInventory()) {
      loadInvPrefs();
      announceInvPrefs();
    }
    for (const name of open)
      if (changed || !previous.has(name)) attach(name, true);
    if (scope && state) {
      flight.textContent = state.flying ? "Land" : "Fly";
      flight.classList.toggle("takeoff", !state.flying);
      flight.disabled = !state.flying && state.can_fly === false;
      flight.title = flight.disabled ? "Flight unavailable here" : "";
      travelStatus.textContent = state.travel || "";
    }
    if (visible.has("map") && state) {
      mapYaw = heading();
      byId("mapTravel").textContent = state.travel || "";
      draw();
    }
    if (visible.has("minimap") && miniData && !miniFrame) trackMini();
  }
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) syncMapSources();
    for (const name of visible) {
      cancel(name);
      if (document.hidden) {
        if (name === "map") clearTiles();
        if (name === "minimap") clearMini();
      } else attach(name, false);
    }
  });

  async function perform(op, args = {}, message) {
    const key = scope;
    if (!key || !status || document.hidden) return;
    try {
      const response = await command(op, args);
      if (scope !== key) return;
      if (op === "fly") {
        status.flying = response.flying;
        flight.textContent = response.flying ? "Land" : "Fly";
      }
      notice(message);
    } catch (e) {
      if (scope === key) notice(e.message);
    }
  }
  const home = () => {
    if ((window.cypherConfirmTeleport || confirm)("Teleport this avatar home?"))
      perform("home", {}, "Return home requested.");
  };
  const flight = button("Fly", () =>
    perform("fly", { enabled: !status.flying }, "Flight change requested."),
  );
  const travelStatus = label("span", "", "ctlStatus");
  travel.replaceChildren(
    button("Sit on ground", () => perform("sit", {}, "Sit requested.")),
    button("Stand", () => perform("stand", {}, "Stand requested.")),
    flight,
    button("Go home", home),
    travelStatus,
  );

  travel.children[0].id = "groundSit";
  travel.children[1].id = "standUp";

  // Only static markup is used here. Names and other grid data are always
  // rendered as text, including option labels, canvas text and inventory rows.

  // ui/worldmap/overlay.rs lays panels directly over a full-size map.
  map.innerHTML = `
  <canvas id="regionMap" width="640" height="640" tabindex="0" aria-label="World map. Drag to pan or use arrow keys. Select a point to see coordinates."></canvas>
  <div class="ctlGlass ctlSearchBox">
   <form id="mapSearch" class="ctlBar">
    <input type="search" name="region" maxlength="190" required placeholder="Region, landmark, person or SLURL" aria-label="Region name or SLURL" autocomplete="off">
    <button title="Find" aria-label="Find" type="submit">${art["search-filled"]}</button>
   </form>
   <div id="mapMatches">
     <div id="regionResults" aria-label="Region search results"></div>
     <div id="mapSuggestions" aria-label="Landmarks, residents and teleport history"></div>
   </div>
   <div id="mapMessage" class="ctlStatus" role="status"></div>
  </div>
  <div class="ctlGlass ctlLayers">
   <button type="button" id="mapGlobe" aria-pressed="false" aria-label="Toggle globe view" title="View globe">${art["globe-filled"]}<span id="mapGlobeText">Globe</span></button>
   <details id="savedLocations" name="mapPop">
     <summary aria-label="Saved locations" title="Saved locations">${art["bookmark-filled"]}</summary>
     <div class="ctlGlass ctlSaved">
       <div id="mapDrawerTabs" class="ctlTabs" aria-label="Places on the map" hidden>
         <button value="favorites">Favorites</button><button value="landmarks">Landmarks</button><button value="history">History</button>
         <button value="friends">Friends</button><button value="saved">Saved</button>
       </div>
       <div id="mapBookmarks"><h3>Saved on this device</h3><div id="savedPlaces"></div></div>
       <div id="mapDirectory" hidden>
         <input id="mapFilter" type="search" placeholder="Filter" aria-label="Filter map places" maxlength="96" autocomplete="off">
         <div id="mapEntries"></div>
         <div class="ctlBar"><small id="mapCount" class="ctlFill" role="status"></small>
           <button id="mapPrevious" aria-label="Previous places">${art["chevron-left"]}</button>
           <button id="mapNext" aria-label="Next places">${art["chevron-right"]}</button>
         </div>
       </div>
     </div>
   </details>
   <details id="mapLegend" name="mapPop">
    <summary title="Map layers" aria-label="Map layers">${art["stack-2-filled"]}</summary>
    <div class="ctlOptions ctlGlass">
    <label><input type="checkbox" checked name="globe">Globe at every zoom</label>
    <label><input type="checkbox" checked name="people">People</label>
    <label><input type="checkbox" checked name="landmarks">Landmarks</label>
    <label><input type="checkbox" name="history">Teleport history</label>
    <label><input checked type="checkbox" name="info">Infohubs</label>
    <label><input checked type="checkbox" name="hub">Telehubs</label>
    <label><input type="checkbox" checked name="event">General events</label>
    <label><input type="checkbox" checked name="mature" disabled>Moderate events</label>
    <label><input type="checkbox" name="adult" disabled>Adult events</label>
    <label><input type="checkbox" checked name="land">Land for sale</label>
    <label><input type="checkbox" name="parcels">Property lines in current region</label>
    <label><input type="checkbox" name="collision">Collision parcels in current region</label>
    <label><input checked type="checkbox" name="grid">Region borders</label>
    <label><input checked type="checkbox" name="names">Names</label>
    <label><input type="checkbox" name="coords">Grid coordinates</label>
    <label><input type="checkbox" checked name="double">Double-click to teleport</label>
    <div id="mapAtlas" hidden>
      <label><input checked type="checkbox" name="sectors">Sectors</label>
      <small>ATLAS Agni 1.0<br>Veyrn Ashrynthal (Persistence Lab)<br><a href="https://creativecommons.org/licenses/by/4.0/" target="_blank" rel="noopener noreferrer">CC BY 4.0</a> &middot; Cypher borders and labels</small>
    </div>
    </div>
   </details>
  </div>
  <div class="ctlGlass ctlMapNav">
   <button type="button" id="mapIn" aria-label="Zoom in" title="Zoom in">${art["plus"]}</button>
   <button type="button" id="mapOut" aria-label="Zoom out" title="Zoom out">${art["minus"]}</button>
   <button id="mapHere" type="button" title="Center map on my position" aria-label="Center map on my position">${art["current-location-filled"]}</button>
   <button type="button" id="mapHome" title="Go Home" aria-label="Go Home">${art["home-filled"]}</button>
  </div>
  <div id="mapPosition"></div><div id="mapTip" hidden></div>
  <div class="ctlGlass ctlDetails" hidden>
  <div class="ctlBar"><h3 id="regionSelection"></h3><small id="pointDistance"></small>
  <button id="showSelection" type="button" title="Center on selection" aria-label="Center on selection" disabled>${art["focus-centered"]}</button>
  <button id="closeSelection" type="button" title="Close details" aria-label="Close details">${art["x"]}</button>
  </div>
  <form id="mapGo">
    <div class="ctlCoordinates">
     <label>X<input name="x" type="number" min="0" max="255" step="1" required value="128"></label>
     <label>Y<input name="y" type="number" min="0" max="255" step="1" required value="128"></label>
     <label>Z<input name="z" type="number" min="0" max="4096" step="1" required value="30"></label>
    </div>
    <div class="ctlBar">
    <button type="submit" id="mapTeleport" class="primary" disabled>${art["location-filled"]}Teleport</button>
    <button type="button" id="savePlace" title="Save on this device" aria-label="Save on this device" disabled>${art["bookmark-filled"]}</button>
    <button type="button" id="mapCopy" title="Copy SLURL" aria-label="Copy SLURL" disabled>${art["copy-filled"]}</button>
    <button type="button" id="mapPath" title="Add to path" aria-label="Add to path" disabled>${art["route"]}Add to path</button>
    </div>
  </form>
  <div id="mapTravel" role="status"></div>
  </div>`;
  const details = map.querySelector(".ctlDetails");
  byId("closeSelection").onclick = () => {
    details.hidden = true;
    selected = trackedPerson = null;
    followsAvatar = false;
    selectionState();
    draw();
    drawMini();
  };
  map.addEventListener("pointerdown", (e) => {
    if (worldContext.contains(e.target)) return;
    for (const d of map.querySelectorAll("details[open]"))
      if (!d.contains(e.target)) d.open = false;
  });

  const canvas = byId("regionMap"),
    ctx = canvas.getContext("2d"),
    go = byId("mapGo"),
    search = byId("mapSearch");
  const fields = ["x", "y", "z"].map((k) => go.elements.namedItem(k));
  const position = () => fields.map((el) => el.valueAsNumber);
  const ratings = { 13: "G", 21: "M", 42: "A", 254: "Offline" };
  let regionMap,
    center = null,
    query = "",
    selected,
    pendingPick,
    followHere = false,
    followsAvatar = false,
    trackedPerson = null;

  const same = (a, b) => a && b && a[0] === b[0] && a[1] === b[1];
  const validGrid = (g) =>
    Array.isArray(g) &&
    g.length === 2 &&
    g.every((n) => Number.isInteger(n) && n >= 0 && n <= 65535);
  const avatarGrid = () =>
    validGrid(status?.grid) ? status.grid : regionMap?.here;
  const bounded = (v, max) => Math.min(max, Math.max(0, Math.floor(v)));
  const placeKey = () => "cypher-locations-" + scope.split("/")[0];
  function places() {
    try {
      const records = JSON.parse(localStorage.getItem(placeKey()) || "[]");
      return records.filter(
        (p) =>
          validGrid(p.grid) &&
          typeof p.name === "string" &&
          Array.isArray(p.position) &&
          p.position.length === 3 &&
          p.position.every(Number.isFinite),
      );
    } catch {
      return [];
    }
  }
  function save(records) {
    try {
      localStorage.setItem(placeKey(), JSON.stringify(records));
      showPlaces();
    } catch {
      notice("This browser cannot store locations.");
    }
  }
  function showPlaces() {
    const entries = places();
    byId("savedPlaces").replaceChildren(
      ...entries.map((p, i) => {
        const row = label("div", "", "ctlPlace");
        const open = button(p.name + "  ·  " + p.position.join(", "), () => {
          byId("savedLocations").open = false;
          select(p, p.position);
          center = p.grid;
          goToRegion(center, p.position);
          query = "";
          search.reset();
          openMap();
        });
        const key = scope;
        placeActions(
          open,
          {
            name: p.name,
            location: { grid: p.grid, region: p.name, position: p.position },
          },
          () =>
            !!key &&
            key === scope &&
            drawer.open &&
            drawerTab === "saved" &&
            open.isConnected &&
            visible.has("map") &&
            !document.hidden,
        );
        const remove = button("×", () => {
          entries.splice(i, 1);
          save(entries);
        });
        remove.setAttribute("aria-label", "Remove " + p.name);
        row.append(open, remove);
        return row;
      }),
    );
    if (!entries.length)
      byId("savedPlaces").textContent = "No saved locations.";
  }
  function resetMap() {
    mapSuggestions.replaceChildren();
    hideContext();
    cancelLookup();
    byId("mapTip").hidden = true;
    query = "";
    center = null;
    selected = trackedPerson = null;
    followsAvatar = false;
    regionMap = null;
    details.hidden = true;
    byId("savedLocations").open = false;
    byId("mapLegend").open = false;
    byId("mapPosition").textContent = "";
    ctx?.clearRect(0, 0, canvas.width, canvas.height);
    pendingPick = null;
    followHere = false;
    camera.reset();
    search.reset();
    go.reset();
    byId("savedPlaces").replaceChildren();
    byId("regionResults").replaceChildren();
    byId("mapMessage").textContent = "";
    clearTiles();
    selectionState();
    draw();
  }
  function selectionState() {
    const r = selected;
    byId("regionSelection").textContent = r
      ? (trackedPerson ? trackedPerson.name + " · " : "") +
        r.name +
        (r.access ? "  ·  " + (ratings[r.access] || "Unavailable") : "")
      : "Select a region";
    byId("mapTeleport").disabled = !r?.allowed || followsAvatar;
    byId("savePlace").disabled = !r?.allowed;
    byId("showSelection").disabled = !r;
    byId("mapPath").disabled = byId("mapCopy").disabled = !r?.allowed;
  }
  function select(r, p) {
    pendingPick = null;
    selected = r;
    trackedPerson = null;
    followsAvatar = false;
    details.hidden = !r;
    if (p)
      fields.forEach((f, i) => {
        f.value = bounded(p[i], i === 2 ? 4096 : 255);
      });
    selectionState();
    draw();
    drawMini();
  }
  const layers = Object.fromEntries(
    [...byId("mapLegend").querySelectorAll("input")].map((el) => [el.name, el]),
  );
  const markerHits = [];
  byId("mapLegend").onchange = () => {
    storeMapPrefs();
    syncMapSources();
    draw();
  };
  byId("showSelection").onclick = () => {
    if (selected) {
      center = selected.grid;
      goToRegion(center, position());
      openMap();
    }
  };
  byId("mapPath").onclick = () => {
    if (
      !selected?.allowed ||
      !scope ||
      !visible.has("map") ||
      !go.reportValidity()
    )
      return;
    document.dispatchEvent(
      new CustomEvent("cypher-waypoint", {
        detail: {
          region: selected.name,
          grid: [...selected.grid],
          position: position(),
        },
      }),
    );
    document.dispatchEvent(new Event("cypher-show-path"));
  };
  byId("mapCopy").onclick = async () => {
    if (
      !selected?.allowed ||
      !scope ||
      !visible.has("map") ||
      !go.reportValidity()
    )
      return;
    try {
      await navigator.clipboard.writeText(
        "https://maps.secondlife.com/secondlife/" +
          encodeURIComponent(selected.name) +
          "/" +
          position().join("/"),
      );
      notice("SLURL copied.");
    } catch {
      notice("Clipboard unavailable in this browser.");
    }
  };
  byId("savePlace").onclick = () => {
    if (!selected?.allowed || !go.reportValidity()) return;
    const p = {
      name: selected.name,
      grid: selected.grid,
      position: position(),
    };
    notice("Saved on this device.");
    save(
      [
        p,
        ...places().filter(
          (r) =>
            !same(r.grid, p.grid) ||
            r.position.some((v, i) => v !== p.position[i]),
        ),
      ].slice(0, 64),
    );
  };
  go.onsubmit = (e) => {
    e.preventDefault();
    if (
      byId("mapTeleport").disabled ||
      followsAvatar ||
      !selected?.allowed ||
      !go.reportValidity()
    )
      return;
    const target = selected,
      p = position();
    if (
      (window.cypherConfirmTeleport || confirm)(
        "Teleport to " + target.name + " (" + p.join(", ") + ")?",
      )
    ) {
      perform(
        "teleport",
        { region: target.name, center: target.grid, position: p },
        "Teleport requested.",
      );
    }
  };
  go.oninput = () => {
    trackedPerson = null;
    followsAvatar = false;
    selectionState();
    draw();
  };
  byId("mapHere").onclick = () => {
    center = null;
    query = "";
    search.reset();
    select(null);
    followHere = true;
    openMap();
  };
  byId("mapHome").onclick = home;
  let searchPoint;
  search.onsubmit = (e) => {
    e.preventDefault();
    query = search.elements.namedItem("region").value.trim();
    refreshSuggestions();
    searchPoint = null;
    const parts = query.match(
      /^(?:(?:https?:\/\/maps\.secondlife\.com\/secondlife|secondlife:)\/+)?([^/]+)\/(\d+)\/(\d+)\/(\d+)\/?$/i,
    );
    if (parts) {
      try {
        query = decodeURIComponent(parts[1]);
      } catch {
        notice("Invalid region name.");
        return;
      }
      searchPoint = parts.slice(2).map(Number);
      if (searchPoint.some((n, i) => n > (i === 2 ? 4096 : 255))) {
        notice("Invalid location coordinates.");
        return;
      }
    }
    if (query) {
      pendingPick = null;
      openMap();
    }
  };
  // Region coordinates identify simulator blocks. The camera itself keeps
  // its fractional focus as the user drags, including out over open ocean.
  const atlas =
    typeof createSectorAtlas === "function" ? createSectorAtlas(repaint) : null;
  const showSectors = () => regionMap?.agni === true && layers.sectors.checked;
  const camera = createWorldGlobe(
    canvas,
    draw,
    (cell, scale) => {
      if (
        scale > 32 &&
        validGrid(cell) &&
        !same(center, cell) &&
        !query &&
        !pendingPick
      ) {
        center = cell;
        openMap(true);
      }
    },
    (p, x, y) => {
      if (!regionMap) return;
      const hit = markerAt(x, y);
      if (hit) {
        if (hit.location) {
          showOnMap(hit.location);
          return;
        }
        select(hit.r, [
          hit.position[0],
          hit.position[1],
          hit.position[2] ?? 30,
        ]);
        byId("mapMessage").textContent = hit.name;
        return;
      }
      if (!p) {
        details.hidden = true;
        return;
      }
      const cell = p.map(Math.floor);
      if (!validGrid(cell)) return;
      const location = [
        Math.round((p[0] - cell[0]) * 256),
        Math.round((p[1] - cell[1]) * 256),
        fields[2].valueAsNumber || 30,
      ];
      const r = regionMap.cells.find((item) => same(item.grid, cell));
      if (r) {
        select(r, location);
        return;
      }
      // Overview pixels are public map imagery only. Wait for a matching
      // simulator record before enabling any teleport or waypoint action.
      select(null);
      center = cell;
      query = "";
      search.reset();
      pendingPick = { cell, location };
      openMap();
    },
    (x, y, point) => {
      const marker = markerAt(x, y);
      const r =
        point &&
        regionMap?.cells?.find((row) => same(row.grid, point.map(Math.floor)));
      const summary =
        r &&
        [
          r.name,
          ratings[r.access],
          r.agents != null ? r.agents + " nearby" : null,
          layers.coords.checked ? r.grid.join(", ") : null,
        ]
          .filter(Boolean)
          .join(" · ");
      const tip = byId("mapTip");
      const text =
        marker?.name ||
        summary ||
        (point &&
          layers.names.checked &&
          showSectors() &&
          atlas?.tooltip(...point));
      tip.hidden = !text;
      if (!text) return;
      tip.textContent = text;
      tip.style.left =
        Math.max(
          3,
          Math.min(canvas.clientWidth - tip.offsetWidth - 3, x + 13),
        ) + "px";
      tip.style.top =
        Math.max(
          3,
          y + tip.offsetHeight + 20 > canvas.clientHeight
            ? y - tip.offsetHeight - 16
            : y + 14,
        ) + "px";
    },
  );
  for (const event of ["pointerleave", "pointerdown", "wheel"])
    canvas.addEventListener(event, () => {
      byId("mapTip").hidden = true;
    });
  function markerAt(x, y) {
    let nearest,
      limit = 10;
    for (const hit of markerHits) {
      const d = Math.hypot(hit.x - x, hit.y - y);
      if (d <= limit) {
        nearest = hit;
        limit = d;
      }
    }
    return nearest;
  }
  function goToRegion(grid, point = null) {
    if (!validGrid(grid)) return;
    // Centre the selected point, not the middle of its 256 m cell.
    // Preserve a detailed local zoom, restoring local scale from orbit.
    const precise =
      Array.isArray(point) &&
      point.length >= 2 &&
      point.slice(0, 2).every((v) => Number.isFinite(v) && v >= 0 && v < 256);
    const dest = grid.map((v, i) => v + (precise ? point[i] / 256 : 0.5));
    const scale =
      precise && center && canvas.clientWidth && canvas.clientHeight
        ? camera.sync(canvas.clientWidth, canvas.clientHeight, dest)?.scale
        : null;
    camera.fly(dest, scale > 128 ? Math.log2(scale / 256) : -1);
  }
  byId("mapIn").onclick = () => camera.zoomBy(1);
  byId("mapOut").onclick = () => camera.zoomBy(-1);
  byId("mapGlobe").onclick = () => {
    if (map.dataset.projection === "globe" && regionMap)
      goToRegion(selected?.grid || avatarGrid());
    else camera.overview();
  };
  layers.globe.onchange = () => camera.pin(layers.globe.checked);
  canvas.ondblclick = () => {
    if (map.dataset.projection === "globe" && center)
      goToRegion(pendingPick?.cell || selected?.grid || center);
    else if (selected?.allowed && layers.double.checked && !pendingPick)
      go.requestSubmit();
  };
  function openMap(quiet = false) {
    if (pendingPick && !same(pendingPick.cell, center)) pendingPick = null;
    cancel("map");
    if (!scope || !visible.has("map") || document.hidden) return;
    const id = begin("map");
    showPlaces();
    selectionState();
    const message = byId("mapMessage");
    message.textContent = quiet ? "" : "Reading map…";
    byId("regionResults").replaceChildren();
    let attempt = 0;
    async function read() {
      if (!active(id)) return;
      try {
        const data = await command("map", {
          center,
          query,
          refresh: attempt === 0 || attempt === 2,
        });
        if (!active(id)) return;
        center = data.center;
        regionMap = data;
        layers.mature.disabled = data.mature !== true;
        layers.adult.disabled = data.adult !== true;
        byId("mapAtlas").hidden = !atlas || data.agni !== true;
        if (followHere) {
          followHere = false;
          goToRegion(data.here, status?.position);
        }
        if (pendingPick) {
          const found = data.cells.find((r) => same(r.grid, pendingPick.cell));
          if (found) select(found, pendingPick.location);
        } else if (selected) {
          selected = data.cells.find(
            (r) => same(r.grid, selected.grid) && r.name === selected.name,
          ) || { name: selected.name, grid: selected.grid };
          selectionState();
        } else if (same(center, data.here) && !query && attempt <= 2) {
          select(
            data.cells.find((r) => same(r.grid, center)),
            status?.position,
          );
          followsAvatar = !!selected;
          selectionState();
        }

        draw();
        if (query) {
          byId("regionResults").replaceChildren(
            ...data.results.map((r) => {
              const b = button(
                r.name + "  ·  " + (ratings[r.access] || "Unavailable"),
                () => {
                  center = r.grid;
                  goToRegion(center, searchPoint);
                  select(r, searchPoint || [128, 128, 30]);
                  query = "";
                  search.reset();
                  mapSuggestions.replaceChildren();
                  openMap();
                },
              );
              return b;
            }),
          );
        }
        message.textContent = query
          ? data.results.length
            ? data.results.length + " matches"
            : attempt < 4
              ? "Searching…"
              : mapSuggestions.childElementCount
                ? ""
                : "No matching regions."
          : "";
        if (pendingPick) {
          message.textContent =
            attempt < 4 ? "Looking up region…" : "No region at this location.";
          if (attempt >= 4) pendingPick = null;
        }
        if (attempt++ < 4)
          id.timer = setTimeout(read, attempt < 3 ? 450 : 1200);
        else if (!status?.demo && (!query || selected))
          // The worker rejects map records after five minutes. Refresh
          // them while this floater is visible without moving the camera.
          id.timer = setTimeout(() => {
            attempt = 0;
            read();
          }, 180000);
      } catch (e) {
        if (active(id)) message.textContent = e.message;
      }
    }
    read();
  }

  // The native pyramid uses southwest origins, 256-pixel JPEGs, and
  // a factor of two between levels. As in worldmap::draw_level, public
  // imagery covers the visible area independently of simulator lookups.
  // Picking and teleporting still require a verified simulator record.
  const tiles = new Map();
  let queue = [],
    busy = 0,
    requests = new AbortController(),
    retryTimer = 0,
    paintFrame = 0;
  function repaint() {
    if (!paintFrame)
      paintFrame = requestAnimationFrame(() => {
        paintFrame = 0;
        draw();
      });
  }
  function dispose(entry) {
    if (entry.image) {
      camera.discard(entry.image);
      entry.image.close();
    }
  }
  function clearTiles() {
    camera.pause();
    clearTimeout(retryTimer);
    cancelAnimationFrame(paintFrame);
    paintFrame = 0;
    requests.abort();
    requests = new AbortController();
    for (const entry of tiles.values()) dispose(entry);
    tiles.clear();
    queue = [];
  }
  const reducedMapMotion = matchMedia("(prefers-reduced-motion: reduce)");
  function mapImages() {
    if (status?.phase !== "in_world") return [];
    const wanted = camera.requests(),
      now = performance.now();
    const keep = new Set(),
      coarse = [],
      finer = [],
      current = [];
    let retry = Infinity;
    queue = [];
    clearTimeout(retryTimer);
    function cached(id, list) {
      const t = tiles.get(id);
      if (!t || keep.has(id)) return t;
      keep.add(id);
      if (t.image) {
        const a = reducedMapMotion.matches
          ? 1
          : Math.min(1, (now - t.time) / 250);
        t.alpha = a * a * (3 - 2 * a);
        list.push(t);
        if (a < 1) repaint();
      }
      return t;
    }
    for (const tile of wanted) {
      const t = cached(tile.id, current);
      if (t?.retry <= now) tiles.delete(tile.id);
      if (!tiles.has(tile.id)) queue.push(tile);
      else if (t.retry) retry = Math.min(retry, t.retry);
      if (t?.alpha === 1) continue;
      // Same order as ui/worldmap/mod.rs: parents beneath the four
      // cached child quadrants, then the selected level fading over both.
      for (let level = tile.level + 1; level <= 8; level++) {
        const span = 2 ** (level - 1);
        const parent = cached(
          [level, tile.x - (tile.x % span), tile.y - (tile.y % span)].join(),
          coarse,
        );
        if (parent?.alpha === 1) break;
      }
      if (tile.level > 1) {
        for (const dx of [0, tile.size / 2])
          for (const dy of [0, tile.size / 2])
            cached([tile.level - 1, tile.x + dx, tile.y + dy].join(), finer);
      }
    }
    // 320 is the native *stale* cleanup threshold, never a viewport quota.
    const limit = Math.max(320, keep.size + queue.length);
    for (const [id, t] of tiles) {
      if (tiles.size + queue.length <= limit) break;
      if (keep.has(id) || t.pending) continue;
      dispose(t);
      tiles.delete(id);
    }
    if (Number.isFinite(retry))
      retryTimer = setTimeout(repaint, Math.max(1, retry - now));
    loadNext();
    return coarse.sort((a, b) => b.level - a.level).concat(finer, current);
  }
  async function fetchMapImage({ x, y, level }, signal) {
    const [name, instance] = scope.split("/");
    const response = await fetch("/api/maptile", {
      method: "POST",
      signal,
      headers: {
        "Content-Type": "application/json",
        Authorization: "Bearer " + sessionStorage.cypher,
      },
      body: JSON.stringify({ name, instance, x, y, level }),
    });
    if (
      response.status === 200 &&
      response.headers.get("Content-Type")?.startsWith("image/jpeg")
    )
      return createImageBitmap(await response.blob());
    if (response.status !== 204) throw new Error("Map tile unavailable");
  }
  function loadNext() {
    while (
      busy < 4 &&
      queue.length &&
      scope &&
      visible.has("map") &&
      !document.hidden
    ) {
      const t = queue.shift();
      if (tiles.has(t.id)) continue;
      t.pending = true;
      const signal = requests.signal;
      tiles.set(t.id, t);
      busy++;
      fetchMapImage(t, signal)
        .then((image) => {
          if (!image) {
            t.retry = performance.now() + 600000;
            return;
          }
          if (signal.aborted || tiles.get(t.id) !== t) {
            image.close();
            return;
          }
          t.image = image;
          t.time = performance.now();
        })
        .catch(() => {
          t.retry = performance.now() + 10000;
        })
        .finally(() => {
          t.pending = false;
          if (!signal.aborted) repaint();
          busy--;
          loadNext();
        });
    }
  }
  function draw() {
    if (
      !ctx ||
      !visible.has("map") ||
      document.hidden ||
      !canvas.clientWidth ||
      !canvas.clientHeight
    )
      return;
    const width = canvas.clientWidth,
      height = canvas.clientHeight;
    const ratio = Math.min(2, devicePixelRatio);
    const w = Math.round(width * ratio),
      h = Math.round(height * ratio);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    const style = getComputedStyle(canvas);
    const colour = (name) => style.getPropertyValue("--" + name).trim();
    ctx.fillStyle = colour("page");
    ctx.fillRect(0, 0, width, height);
    markerHits.length = 0;
    if (!regionMap || !center) return;
    const view = camera.sync(
      width,
      height,
      center.map((v) => v + 0.5),
    );
    const { scale: size, project } = view;
    camera.paint(ctx, mapImages(), regionMap.sky);
    const whole = view.globe && view.close < 1;
    map.dataset.projection = whole ? "globe" : "local";
    byId("mapGlobe").setAttribute("aria-pressed", whole);
    byId("mapGlobeText").textContent = whole ? "Local" : "Globe";
    byId("mapGlobe").title = whole ? "Return to local map" : "View globe";
    layers.globe.checked = camera.pinned;
    byId("mapIn").disabled = !camera.zoomIn;
    byId("mapOut").disabled = !camera.zoomOut;
    // Same 1/2/5 progression and 100 px maximum as the native scale bar.
    const scale = byId("mapPosition");
    const reach = (100 * 256) / size;
    const base = 10 ** Math.floor(Math.log10(reach));
    const metres = base * (reach >= 5 * base ? 5 : reach >= 2 * base ? 2 : 1);
    scale.style.setProperty(
      "--scale-width",
      Math.round((metres * size) / 256) + "px",
    );
    scale.textContent = metres >= 1000 ? metres / 1000 + " km" : metres + " m";
    const origin = avatarGrid();
    if (selected && status?.position && origin) {
      const here =
        same(selected.grid, origin) && selected.name === status.region;
      if (followsAvatar && !here) {
        followsAvatar = false;
        selectionState();
      }
      if (followsAvatar)
        fields.forEach((field, i) => {
          if (field !== document.activeElement)
            field.value = bounded(status.position[i], i === 2 ? 4096 : 255);
        });
      const [x, y] = position();
      const distance = Math.hypot(
        (selected.grid[0] - origin[0]) * 256 + x - status.position[0],
        (selected.grid[1] - origin[1]) * 256 + y - status.position[1],
      );
      const hereNow =
        here &&
        distance < 1 &&
        Math.abs(position()[2] - status.position[2]) < 1;
      byId("mapTeleport").disabled =
        !selected.allowed || followsAvatar || hereNow;
      byId("pointDistance").textContent =
        followsAvatar || hereNow
          ? "You are here"
          : Number.isFinite(distance)
            ? distance < 1000
              ? Math.round(distance) + " m"
              : (distance / 1000).toFixed(1) + " km"
            : "";
    } else byId("pointDistance").textContent = "";
    const ramp = (lo, hi) => {
      const t = Math.max(0, Math.min(1, (size - lo) / (hi - lo)));
      return t * t * (3 - 2 * t);
    };
    if (
      size >= 96 &&
      (layers.parcels.checked || layers.collision.checked) &&
      same(mapRadar?.grid, origin) &&
      mapRadar?.parcels
    )
      worldParcels(project, origin, size, width, height);
    // Native sectors::region_border_lines draws each shared side once.
    if (layers.grid.checked && size > 20) {
      const occupied = new Set(regionMap.cells.map((r) => r.grid.join()));
      ctx.save();
      ctx.beginPath();
      for (const {
        grid: [gx, gy],
      } of regionMap.cells) {
        const side = (x, y, u, v) => {
          const a = project(x, y),
            b = project(u, v);
          if (a[2] <= 0 || b[2] <= 0) return;
          ctx.moveTo(a[0], a[1]);
          ctx.lineTo(b[0], b[1]);
        };
        side(gx, gy, gx, gy + 1);
        side(gx, gy, gx + 1, gy);
        if (!occupied.has([gx + 1, gy].join()))
          side(gx + 1, gy, gx + 1, gy + 1);
        if (!occupied.has([gx, gy + 1].join()))
          side(gx, gy + 1, gx + 1, gy + 1);
      }
      ctx.strokeStyle = "white";
      ctx.lineWidth = 1;
      ctx.globalAlpha = 0.16 * ramp(20, 56);
      ctx.stroke();
      ctx.restore();
    }
    if (showSectors())
      atlas?.paint(ctx, view, width, height, layers.names.checked);
    if (size > 32)
      for (const r of regionMap.cells) {
        const [x, y, z] = project(r.grid[0], r.grid[1] + 1);
        if (z <= 0 || x > width || y > height || x + size < 0 || y + size < 0)
          continue;
        if (r.access === 254) {
          ctx.fillStyle = "rgba(50,0,0,.4)";
          ctx.fillRect(x, y, size, size);
        }
        // ui/worldmap::region_label and widgets::maturity_style. Access
        // affects the badge and actions, never replaces a tile with a slab.
        if (size > 80 && layers.names.checked) {
          ctx.save();
          ctx.beginPath();
          ctx.rect(x, y, size, size);
          ctx.clip();
          ctx.globalAlpha = ramp(80, 96);
          let left = x + 5;
          const mid = y + size - 12;
          ctx.textBaseline = "middle";
          const badge = {
            13: ["G", colour("accent"), "white"],
            21: ["M", "white", colour("ink")],
            42: ["A", "#d92d2d", "white"],
          }[r.access];
          if (badge) {
            ctx.beginPath();
            ctx.roundRect(left, mid - 6.5, 13, 13, 2);
            ctx.fillStyle = badge[1];
            ctx.fill();
            ctx.textAlign = "center";
            ctx.fillStyle = badge[2];
            ctx.font = "bold 10px " + style.fontFamily;
            ctx.fillText(badge[0], left + 6.5, mid + 0.5);
            left += 17;
          }
          ctx.textAlign = "left";
          ctx.font = "600 11.5px " + style.fontFamily;
          ctx.shadowColor = "rgba(0,0,0,.78)";
          ctx.shadowOffsetY = 1;
          ctx.fillStyle = "white";
          ctx.fillText(r.name, left, mid);
          if (
            layers.coords.checked ||
            (layers.people.checked && r.agents != null)
          ) {
            ctx.save();
            ctx.font = "10.5px " + style.fontFamily;
            ctx.fillStyle = colour("text");
            const labels = [];
            if (layers.coords.checked) labels.push(r.grid.join(", "));
            if (layers.people.checked && r.agents != null)
              labels.push(r.agents + " nearby");
            ctx.fillText(labels.join(" · "), left, mid - 15);
            ctx.restore();
          }
          if (r.access === 254) {
            left += ctx.measureText(r.name).width;
            ctx.font = "10.5px " + style.fontFamily;
            ctx.fillStyle = "rgba(255,255,255,.75)";
            ctx.fillText(" · Offline", left, mid);
          }
          ctx.restore();
        }
        for (const item of regionMap.markers || []) {
          if (!same(r.grid, item.grid) || !layers[item.kind]?.checked) continue;
          if (layers[item.kind].disabled) continue;
          const [mx, my, mz] = project(
            item.grid[0] + item.position[0] / 256,
            item.grid[1] + item.position[1] / 256,
          );
          if (mz <= 0) continue;
          const land = item.kind === "land",
            event = ["event", "mature", "adult"].includes(item.kind);
          const fill = land
            ? colour("green")
            : event
              ? colour("bad")
              : colour("text");
          drawMarker(
            ctx,
            mx,
            my,
            land
              ? "tag"
              : event
                ? "calendar-event"
                : item.kind === "info"
                  ? "info-circle"
                  : "building-broadcast-tower",
            fill,
            colour("ink"),
          );
          const label = land
            ? "Land for sale"
            : event
              ? { event: "General", mature: "Moderate", adult: "Adult" }[
                  item.kind
                ] + " event"
              : item.kind === "info"
                ? "Infohub"
                : "Telehub";
          const info =
            land && item.extra > 0
              ? [
                  item.extra + " m²",
                  "L$" + item.extra2,
                  "L$" + (item.extra2 / item.extra).toFixed(1) + "/m²",
                ]
              : event && item.extra > 0
                ? [
                    new Date(item.extra * 1000).toISOString().slice(11, 16) +
                      " UTC",
                  ]
                : [];
          const z = event && item.extra2 > 0 ? Math.min(item.extra2, 4096) : 30;
          markerHits.push({
            x: mx,
            y: my,
            name: [item.name, label, ...info].filter(Boolean).join(" · "),
            r,
            position: [...item.position.slice(0, 2), z],
          });
        }
      }
    const screen = (grid, p) =>
      project(grid[0] + p[0] / 256, grid[1] + p[1] / 256);
    drawPersonalMarkers(screen, size, width, height, colour);
    if (origin && status?.position) {
      const [x, y, z] = screen(origin, status.position);
      if (z > 0) {
        const yaw = mapYaw;
        ctx.save();
        ctx.translate(x, y);
        ctx.beginPath();
        if (Number.isFinite(yaw)) {
          // Stream heading is clockwise from north. Project the direction
          // into the same tangent plane as our marker on a rotated globe.
          const [fx, fy] = screen(origin, [
            status.position[0] + Math.sin(yaw),
            status.position[1] + Math.cos(yaw),
          ]);
          ctx.rotate(Math.atan2(fy - y, fx - x));
          ctx.moveTo(9, 0);
          ctx.lineTo(-7, 6.5);
          ctx.lineTo(-3.5, 0);
          ctx.lineTo(-7, -6.5);
          ctx.closePath();
        } else ctx.arc(0, 0, 5, 0, 2 * Math.PI);
        ctx.strokeStyle = "rgba(0,0,0,.6)";
        ctx.lineWidth = 2;
        ctx.stroke();
        ctx.fillStyle = colour("accent");
        ctx.fill();
        ctx.restore();
      }
    }
    if (selected && !followsAvatar && position().every(Number.isFinite)) {
      const [x, y, z] = screen(selected.grid, position());
      if (z > 0 && (x < 0 || y < 0 || x > width || y > height))
        trackingMark(ctx, x, y, width, height, colour("bad"), 0);
      else if (z > 0) {
        if (size > 32) {
          const [l, t] = project(selected.grid[0], selected.grid[1] + 1);
          ctx.strokeStyle = colour("green");
          ctx.lineWidth = 2;
          ctx.strokeRect(l + 1, t + 1, size - 2, size - 2);
        }
        ctx.save();
        ctx.translate(x - 12, y - 22);
        ctx.fillStyle = colour("bad");
        ctx.strokeStyle = colour("ink");
        ctx.lineWidth = 2;
        ctx.stroke(pinShape);
        ctx.fill(pinShape, "evenodd");
        ctx.restore();
      }
    }
  }
  const pinShape = new Path2D(
    "M12 22 Q3 14 3 10 A9 9 0 1 1 21 10 Q21 14 12 22 M15 10 A3 3 0 1 1 9 10 A3 3 0 1 1 15 10",
  );
  new ResizeObserver(draw).observe(canvas);
  search.oninput = () => {
    refreshSuggestions();
    if (query) {
      query = "";
      byId("regionResults").replaceChildren();
      byId("mapMessage").textContent = "";
    }
  };

  // The same filled Tabler glyphs as ui/worldmap/overlay.rs. Build each
  // path once rather than decoding an SVG for every visible point.
  const markerGlyphs = Object.fromEntries(
    Object.entries({
      tag: "M11.172 2a3 3 0 0 1 2.121 .879l7.71 7.71a3.41 3.41 0 0 1 0 4.822l-5.592 5.592a3.41 3.41 0 0 1 -4.822 0l-7.71 -7.71a3 3 0 0 1 -.879 -2.121v-5.172a4 4 0 0 1 4 -4zm-3.672 3.5a2 2 0 0 0 -1.995 1.85l-.005 .15a2 2 0 1 0 2 -2",
      "calendar-event":
        "M16 2a1 1 0 0 1 .993 .883l.007 .117v1h1a3 3 0 0 1 2.995 2.824l.005 .176v12a3 3 0 0 1 -2.824 2.995l-.176 .005h-12a3 3 0 0 1 -2.995 -2.824l-.005 -.176v-12a3 3 0 0 1 2.824 -2.995l.176 -.005h1v-1a1 1 0 0 1 1.993 -.117l.007 .117v1h6v-1a1 1 0 0 1 1 -1m3 8h-14v8.625c0 .705 .386 1.286 .883 1.366l.117 .009h12c.513 0 .936 -.53 .993 -1.215l.007 -.16zm-9 4a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-2a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1z",
      "info-circle":
        "M12 2c5.523 0 10 4.477 10 10a10 10 0 0 1 -19.995 .324l-.005 -.324l.004 -.28c.148 -5.393 4.566 -9.72 9.996 -9.72zm0 9h-1l-.117 .007a1 1 0 0 0 0 1.986l.117 .007v3l.007 .117a1 1 0 0 0 .876 .876l.117 .007h1l.117 -.007a1 1 0 0 0 .876 -.876l.007 -.117l-.007 -.117a1 1 0 0 0 -.764 -.857l-.112 -.02l-.117 -.006v-3l-.007 -.117a1 1 0 0 0 -.876 -.876l-.117 -.007zm.01 -3l-.127 .007a1 1 0 0 0 0 1.986l.117 .007l.127 -.007a1 1 0 0 0 0 -1.986l-.117 -.007z",
      "building-broadcast-tower":
        "M12 10a2 2 0 0 1 1.497 3.327l2.452 7.357a1 1 0 1 1 -1.898 .632l-.44 -1.316h-3.224l-.438 1.317a1 1 0 0 1 -1.152 .663l-.113 -.03a1 1 0 0 1 -.633 -1.265l2.452 -7.357a2 2 0 0 1 -.503 -1.328l.005 -.15a2 2 0 0 1 1.995 -1.85 M18.093 4.078a10 10 0 0 1 3.137 11.776a1 1 0 0 1 -1.846 -.77a8 8 0 1 0 -14.769 0a1 1 0 0 1 -1.846 .77a10 10 0 0 1 15.324 -11.776 M15.657 7.243a6 6 0 0 1 1.882 7.066a1 1 0 1 1 -1.846 -.77a4 4 0 1 0 -7.384 0a1 1 0 1 1 -1.846 .77a6 6 0 0 1 9.194 -7.066",
      "map-pin":
        "M18.364 4.636a9 9 0 0 1 .203 12.519l-.203 .21l-4.243 4.242a3 3 0 0 1 -4.097 .135l-.144 -.135l-4.244 -4.243a9 9 0 0 1 12.728 -12.728zm-6.364 3.364a3 3 0 1 0 0 6a3 3 0 0 0 0 -6",
      flag: "M4 5a1 1 0 0 1 .3 -.714a6 6 0 0 1 8.213 -.176l.351 .328a4 4 0 0 0 5.272 0l.249 -.227c.61 -.483 1.527 -.097 1.61 .676l.005 .113v9a1 1 0 0 1 -.3 .714a6 6 0 0 1 -8.213 .176l-.351 -.328a4 4 0 0 0 -5.136 -.114v6.552a1 1 0 0 1 -1.993 .117l-.007 -.117v-16z",
    }).map(([key, path]) => [key, new Path2D(path)]),
  );
  // Reuse the native Mini-Map's redacted parcel cells. Project each 4 m
  // edge on the same globe as the tile, including the transition to local.
  function worldParcels(project, grid, size, w, h) {
    const [gx, gy] = grid;
    const [mx, my, mz] = project(gx + 0.5, gy + 0.5);
    if (mz <= 0 || mx < -size || mx > w + size || my < -size || my > h + size)
      return;
    const lines = new Path2D(),
      sale = new Path2D(),
      auction = new Path2D(),
      blocked = new Path2D();
    for (const [index, bits] of mapRadar.parcels) {
      const x = gx + (index % 64) / 64,
        y = gy + Math.floor(index / 64) / 64,
        step = 1 / 64;
      const [u, v, d] = project(x, y);
      if (d <= 0) continue;
      const [ex, ey] = project(x + step, y),
        [nx, ny] = project(x, y + step);
      if (layers.parcels.checked) {
        if (bits & 128) {
          lines.moveTo(u, v);
          lines.lineTo(ex, ey);
        }
        if (bits & 64) {
          lines.moveTo(u, v);
          lines.lineTo(nx, ny);
        }
      }
      const kind = bits & 7;
      const target =
        layers.collision.checked && bits & 8
          ? blocked
          : layers.parcels.checked && layers.land.checked
            ? kind === 4
              ? sale
              : kind === 5
                ? auction
                : null
            : null;
      if (target) {
        const [tx, ty] = project(x + step, y + step);
        target.moveTo(u, v);
        target.lineTo(ex, ey);
        target.lineTo(tx, ty);
        target.lineTo(nx, ny);
        target.closePath();
      }
    }
    ctx.save();
    for (const [path, fill] of [
      [sale, "rgba(255,255,128,.6)"],
      [auction, "rgba(165,77,255,.55)"],
      [blocked, "rgba(245,46,60,.38)"],
    ]) {
      ctx.fillStyle = fill;
      ctx.fill(path);
    }
    ctx.strokeStyle = "rgba(255,255,255,.65)";
    ctx.lineWidth = 1;
    ctx.stroke(lines);
    ctx.restore();
  }
  const cameraGlyph = label("span", "");
  cameraGlyph.innerHTML = art["camera-filled"];
  markerGlyphs.camera = new Path2D(
    [...cameraGlyph.querySelectorAll('path:not([fill="none"])')]
      .map((p) => p.getAttribute("d"))
      .join(" "),
  );
  function drawMarker(g, x, y, glyph, color, outline) {
    const path = markerGlyphs[glyph];
    g.save();
    g.translate(x, y);
    g.scale(0.83, 0.83);
    g.translate(-12, -12);
    g.strokeStyle = outline;
    g.lineWidth = 2;
    g.stroke(path);
    g.fillStyle = color;
    g.fill(path, "evenodd");
    g.restore();
  }
  let mapRadar = null,
    radarEpoch = 0,
    mapRadarTimer = 0,
    mapCatalog = null,
    placesEpoch = 0,
    placeDebounce = 0;
  const mapSuggestions = byId("mapSuggestions");
  const mapPrefsKey = () => "cypher-map-prefs-v2-" + scope.split("/")[0];
  function storeMapPrefs() {
    if (!scope) return;
    const values = {
      scale: miniScale,
      rotate: miniRotate,
      doubleClick: byId("miniClick").value,
    };
    for (const [key, el] of Object.entries(layers)) values[key] = el.checked;
    for (const el of miniMenu.querySelectorAll("input"))
      values[el.id] = el.checked;
    try {
      localStorage.setItem(mapPrefsKey(), JSON.stringify(values));
    } catch {}
  }
  function restoreMapPrefs() {
    let options = {};
    try {
      options = JSON.parse(localStorage.getItem(mapPrefsKey())) || {};
    } catch {}
    for (const [key, el] of Object.entries(layers))
      el.checked = options[key] ?? el.defaultChecked;
    for (const el of miniMenu.querySelectorAll("input"))
      el.checked = options[el.id] ?? el.defaultChecked;
    miniScale = Number.isFinite(options.scale)
      ? Math.min(4096, Math.max(32, options.scale))
      : 128;
    miniRotate = options.rotate === true;
    byId("miniClick").value = ["none", "map", "teleport"].includes(
      options.doubleClick,
    )
      ? options.doubleClick
      : "teleport";
    if (camera.pinned !== layers.globe.checked)
      camera.pin(layers.globe.checked);
  }
  function needsRadar() {
    return (
      visible.has("minimap") ||
      (visible.has("map") &&
        (layers.people.checked ||
          layers.parcels.checked ||
          layers.collision.checked ||
          !!trackedPerson ||
          byId("savedLocations").open))
    );
  }
  function syncMapSources() {
    if (
      !scope ||
      !status?.desktop ||
      document.hidden ||
      (!visible.has("map") && !visible.has("minimap"))
    )
      return;
    if (!mapRadarTimer && needsRadar()) {
      const epoch = ++radarEpoch;
      async function readRadar() {
        mapRadarTimer = -1;
        if (epoch !== radarEpoch) return;
        if (document.hidden || !needsRadar()) {
          mapRadarTimer = 0;
          return;
        }
        try {
          const parcels =
            (visible.has("minimap") && byId("miniParcels").checked) ||
            (visible.has("map") &&
              (layers.parcels.checked || layers.collision.checked));
          const info = await command("places", {
            action: "radar",
            input: {
              parcels,
              mini: visible.has("minimap"),
              generation: mapRadar?.parcels ? mapRadar.generation : null,
            },
          });
          if (epoch !== radarEpoch) return;
          if (!same(info.grid, status?.grid) || !Array.isArray(info.people))
            throw Error();
          if (
            !info.parcels &&
            same(info.grid, mapRadar?.grid) &&
            info.generation === mapRadar?.generation
          )
            info.parcels = mapRadar.parcels;
          mapRadar = info;
          updateTracking();
          updateFriends();
          miniNeighbours();
          drawMini();
          draw();
        } catch {
          if (epoch === radarEpoch) {
            mapRadar = null;
            updateTracking();
            updateFriends();
            miniNeighbours();
            drawMini();
            draw();
          }
        }
        if (epoch === radarEpoch)
          mapRadarTimer = setTimeout(
            readRadar,
            visible.has("minimap") || trackedPerson ? 2000 : 4500,
          );
      }
      readRadar();
    }
    if (!visible.has("map")) return;
    if (!mapCatalog || Date.now() - mapCatalog.at > 120000) {
      const cache = (mapCatalog = {
        at: Date.now(),
        landmarks: [],
        history: [],
      });
      const key = scope;
      for (const action of ["landmarks", "history"]) {
        command("places", { action, category: "name", offset: 0 })
          .then((data) => {
            if (cache !== mapCatalog || key !== scope) return;
            cache[action] = data.rows || [];
            draw();
          })
          .catch(() => {});
      }
    }
  }
  function radarPosition(person) {
    return {
      grid: mapRadar.grid,
      region: mapRadar.region,
      position: [
        person.position[0],
        person.position[1],
        person.altitude === false ? 0 : person.position[2],
      ],
    };
  }
  function liveSighting(id) {
    if (!id || !same(status?.grid, mapRadar?.grid)) return;
    return mapRadar.people.find(
      (p) =>
        p.id === id &&
        p.position?.length === 3 &&
        p.position.every(Number.isFinite),
    );
  }
  function trackResident(id, open = false) {
    const person = liveSighting(id);
    if (!person) return notice("Resident is no longer on radar.");
    const place = radarPosition(person);
    if (open) showOnMap(place);
    else {
      const current = regionMap?.cells.find(
        (c) => c.name === place.region && same(c.grid, place.grid),
      );
      select(
        current || { name: place.region, grid: place.grid },
        place.position,
      );
    }
    trackedPerson = { id, name: person.name || "Resident" };
    selectionState();
    syncMapSources();
    drawMini();
  }
  function updateTracking() {
    if (!trackedPerson) return;
    const person = liveSighting(trackedPerson.id);
    if (!person || !same(selected?.grid, mapRadar?.grid)) {
      select(null);
      fields.forEach((field) => (field.value = ""));
      notice("Tracking stopped. Resident is no longer on radar.");
      return;
    }
    trackedPerson.name = person.name || "Resident";
    const place = radarPosition(person);
    fields.forEach(
      (field, i) =>
        (field.value = bounded(place.position[i], i === 2 ? 4096 : 255)),
    );
    selectionState();
  }
  function drawPersonalMarkers(screen, size, width, height, color) {
    const project = (p) => {
      if (!validGrid(p?.grid) || !p?.position?.every(Number.isFinite)) return;
      const [x, y, z] = screen(p.grid, p.position);
      if (z > 0 && x >= -8 && y >= -8 && x < width + 8 && y < height + 8)
        return [x, y];
    };
    if (layers.people.checked && size > 32 && mapRadar) {
      for (const person of mapRadar.people) {
        const location = radarPosition(person);
        const point = project(location);
        if (!point) continue;
        const [x, y] = point;
        ctx.beginPath();
        ctx.arc(x, y, 4, 0, 2 * Math.PI);
        ctx.fillStyle = color(person.friend ? "accent" : "green");
        ctx.strokeStyle = color("ink");
        ctx.lineWidth = 1.5;
        ctx.fill();
        ctx.stroke();
        markerHits.push({
          name: person.name || "Resident",
          x,
          y,
          location,
          person,
        });
      }
    }
    if (!mapCatalog) return;
    for (const type of ["history", "landmarks"]) {
      if (!layers[type].checked) continue;
      for (const item of mapCatalog[type]) {
        const point = project(item.location);
        if (!point) continue;
        const [x, y] = point;
        const landmark = type === "landmarks";
        drawMarker(
          ctx,
          x,
          y - 7,
          landmark ? "map-pin" : "flag",
          color(landmark ? "bad" : "green"),
          color("ink"),
        );
        markerHits.push({
          name: item.name,
          x,
          y: y - 7,
          location: item.location,
        });
      }
    }
  }
  let locating = 0;
  const resolvingText = "Resolving landmark…";
  function cancelLookup() {
    locating++;
    const message = byId("mapMessage");
    if (message.textContent === resolvingText) message.textContent = "";
  }
  async function locate(row, current, purpose = "map") {
    if (!current()) return;
    cancelLookup();
    const request = locating;
    // Two destinations can be requested from the same open page. A late
    // first resolution must not override the second map selection or copy.
    const live = () => request === locating && current();
    function reveal(point) {
      if (!live()) return;
      if (
        !validGrid(point?.grid) ||
        typeof point?.region !== "string" ||
        !point.region.trim() ||
        !Array.isArray(point.position) ||
        point.position.length !== 3 ||
        !point.position.every(Number.isFinite)
      )
        return notice("Location unavailable.");
      const { grid, region, position } = point;
      if (purpose === "position" || purpose === "link") {
        // Never synthesize a public SLURL from a browser bookmark. Only
        // the viewer knows which grid a resolved destination belongs to.
        if (
          purpose === "link" &&
          !/^(?:https?:\/\/maps\.secondlife\.com\/secondlife\/|hop:\/\/)/.test(
            point.slurl || "",
          )
        )
          return notice("No SLURL available.");
        const text =
          purpose === "link"
            ? point.slurl
            : "<" + position.map((v) => Number(v.toFixed(3))).join(", ") + ">";
        if (!navigator.clipboard?.writeText)
          return notice("Clipboard unavailable in this browser.");
        navigator.clipboard.writeText(text).then(
          () => {
            if (live())
              notice(purpose === "link" ? "SLURL copied." : "Position copied.");
          },
          () => {
            if (live()) notice("Clipboard unavailable in this browser.");
          },
        );
        return;
      }
      byId("savedLocations").open = false;
      if (purpose === "waypoint") {
        document.dispatchEvent(
          new CustomEvent("cypher-waypoint", {
            detail: { region, grid, position, label: row.name },
          }),
        );
        document.dispatchEvent(new Event("cypher-show-path"));
      } else showOnMap(point);
    }
    if (row.location?.region && (purpose !== "link" || row.location.slurl))
      return reveal(row.location);
    if (!row.target) return notice("Location unavailable.");
    try {
      byId("mapMessage").textContent = resolvingText;
      for (let attempt = 0; attempt < 20 && live(); attempt++) {
        const point = await command("places", {
          action: "map",
          target: row.target,
        });
        if (!live()) return;
        if (point.location?.region) {
          byId("mapMessage").textContent = "";
          row.location = point.location;
          return reveal(point.location);
        }
        if (!point.pending) break;
        await new Promise((ok) => setTimeout(ok, 450));
      }
      if (live()) byId("mapMessage").textContent = "Location unavailable.";
    } catch (e) {
      if (live()) notice(e.message);
    } finally {
      if (
        request === locating &&
        byId("mapMessage").textContent === resolvingText
      )
        byId("mapMessage").textContent = "";
    }
  }

  // World Map > Places, sharing the viewer's existing location resolver
  // with the Places and Teleport History floaters. No menu item travels.
  function placeActions(source, row, live) {
    const location = row.location;
    source.title = [
      row.name,
      location?.region || row.region,
      location?.position?.map((v) => Math.round(v)).join(", "),
      row.folder,
      row.note,
    ]
      .filter(Boolean)
      .join("\n");
    source.setAttribute("aria-haspopup", "menu");
    function menu(e) {
      if (!live()) return;
      e.preventDefault();
      e.stopPropagation();
      worldContext.replaceChildren(
        label("strong", row.name || row.region || "Location"),
      );
      const add = (name, run) => {
        const option = button(name, () => {
          hideContext(true);
          if (live()) run();
        });
        worldContext.append(option);
      };
      if (row.location?.region || row.target) {
        add("Show on Map", () => locate(row, live));
        if (row.location?.slurl || row.target)
          add("Copy SLURL", () => locate(row, live, "link"));
        add("Copy position", () => locate(row, live, "position"));
        add("Add waypoint", () => locate(row, live, "waypoint"));
      }
      if (
        row.original &&
        row.target &&
        (drawerTab === "landmarks" || drawerTab === "favorites")
      )
        add("Show in Inventory", () => {
          drawer.open = false;
          document.dispatchEvent(
            new CustomEvent("cypher-inventory-landmark", {
              detail: { token: row.target },
            }),
          );
        });
      const target = source.getBoundingClientRect(),
        r = map.getBoundingClientRect();
      const x = e.clientX || target.left,
        y = e.clientY || target.bottom;
      positionContext(
        ((x - r.left) * map.clientWidth) / r.width,
        ((y - r.top) * map.clientHeight) / r.height,
        source,
      );
    }
    source.oncontextmenu = menu;
    source.onkeydown = (e) => {
      if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) menu(e);
      if (
        (e.ctrlKey || e.metaKey) &&
        e.key.toLowerCase() === "c" &&
        (row.location?.slurl || row.target)
      ) {
        e.preventDefault();
        e.stopPropagation();
        if (!e.repeat) locate(row, live, "link");
      }
    };
  }

  const drawer = byId("savedLocations"),
    drawerTabs = byId("mapDrawerTabs"),
    mapEntries = byId("mapEntries"),
    mapFilter = byId("mapFilter"),
    mapCount = byId("mapCount"),
    prevPlaces = byId("mapPrevious"),
    nextPlaces = byId("mapNext");
  let drawerTab = "saved",
    drawerEpoch = 0,
    drawerTimer;
  function resetDrawer() {
    drawer.open = false;
    drawerEpoch++;
    clearTimeout(drawerTimer);
    drawerTab = "saved";
    mapEntries.replaceChildren();
    mapFilter.value = "";
    mapCount.textContent = "";
    prevPlaces.onclick = nextPlaces.onclick = null;
  }
  drawer.onkeydown = (e) => {
    if (
      !drawer.open ||
      e.defaultPrevented ||
      e.isComposing ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey
    )
      return;
    if (e.key === "Escape") {
      drawer.open = false;
      drawer.querySelector("summary").focus();
    } else {
      const rows = [
        ...drawer.querySelectorAll(
          drawerTab === "saved"
            ? "#savedPlaces .ctlPlace>button:first-child"
            : "#mapEntries button",
        ),
      ];
      if (!rows.length) return;
      const at = rows.indexOf(e.target);
      let to = at;
      if (e.key === "ArrowDown") to = at + 1;
      else if (e.key === "ArrowUp") to = at < 0 ? rows.length - 1 : at - 1;
      else if (e.target === mapFilter && e.key === "Enter") to = 0;
      else if (at < 0) return;
      else if (e.key === "Home") to = 0;
      else if (e.key === "End") to = rows.length - 1;
      else return;
      rows[Math.max(0, Math.min(rows.length - 1, to))].focus();
    }
    e.preventDefault();
    e.stopPropagation();
  };
  drawer.ontoggle = () => {
    if (contextOwner && drawer.contains(contextOwner)) hideContext();
    cancelLookup();
    drawerEpoch++;
    clearTimeout(drawerTimer);
    if (!drawer.open) return;
    syncMapSources();
    openDrawer();
  };
  drawerTabs.onclick = (e) => {
    const b = e.target.closest("button");
    if (!b || b.value === drawerTab) return;
    cancelLookup();
    drawerTab = b.value;
    mapFilter.value = "";
    openDrawer();
  };
  mapFilter.oninput = () => {
    cancelLookup();
    drawerEpoch++;
    clearTimeout(drawerTimer);
    drawerTimer = setTimeout(() => openDrawer(), 220);
  };
  function updateFriends() {
    if (drawer.open && drawerTab === "friends") openDrawer();
  }
  async function openDrawer(offset = 0) {
    if (!drawer.open || !scope || !visible.has("map") || document.hidden)
      return;
    const n = ++drawerEpoch;
    const live = () =>
      n === drawerEpoch &&
      drawer.open &&
      !!scope &&
      visible.has("map") &&
      !document.hidden;
    drawerTabs.hidden = !status?.desktop;
    if (drawerTabs.hidden) drawerTab = "saved";
    for (const b of drawerTabs.children)
      b.setAttribute("aria-pressed", b.value === drawerTab);
    byId("mapDirectory").hidden = drawerTab === "saved";
    byId("mapBookmarks").hidden = drawerTab !== "saved";
    const scroll = mapEntries.scrollTop;
    mapEntries.replaceChildren();
    prevPlaces.hidden = nextPlaces.hidden = true;
    prevPlaces.onclick = nextPlaces.onclick = null;
    if (drawerTab === "saved") return;
    const term = mapFilter.value.trim().toLowerCase();
    const add = (title, subtitle, run) => {
      const row = button("", () => {
        if (live()) run();
      });
      row.append(label("span", title), label("small", subtitle));
      mapEntries.append(row);
      return row;
    };
    if (drawerTab === "friends") {
      const friends = (mapRadar?.people || [])
        .filter((p) => p.friend && p.id && p.name?.toLowerCase().includes(term))
        .sort((a, b) => a.name.localeCompare(b.name));
      for (const person of friends) {
        add(person.name, "Track · " + mapRadar.region, () => {
          drawer.open = false;
          trackResident(person.id, true);
        });
      }
      mapEntries.scrollTop = scroll;
      mapCount.textContent = friends.length
        ? "Nearby friends · " + friends.length
        : "No matching friends on radar.";
      return;
    }
    mapCount.textContent = "Loading…";
    try {
      const reply = await command("places", {
        action: drawerTab,
        category: drawerTab === "favorites" ? "" : "name",
        query: term,
        offset,
      });
      if (!live()) return;
      const rows = reply.rows || [],
        count = reply.count ?? rows.length,
        limit = reply.limit || rows.length;
      for (const row of rows) {
        const subtitle = [
          row.favorite ? "Favorite" : null,
          row.region || row.location?.region || row.folder,
        ]
          .filter(Boolean)
          .join(" · ");
        const item = add(row.name || row.region || "Location", subtitle, () =>
          locate(row, live),
        );
        placeActions(item, row, live);
      }
      mapCount.textContent = rows.length
        ? offset + 1 + "–" + (offset + rows.length) + " of " + count
        : reply.loading
          ? "Loading folders…"
          : "No matching places.";
      prevPlaces.hidden = offset === 0;
      nextPlaces.hidden = !limit || offset + limit >= count;
      prevPlaces.onclick = () => openDrawer(Math.max(0, offset - limit));
      nextPlaces.onclick = () => openDrawer(offset + limit);
    } catch (e) {
      if (live()) mapCount.textContent = e.message || "Places unavailable.";
    }
  }
  function refreshSuggestions() {
    const term = search.elements.region.value.trim();
    const n = ++placesEpoch;
    clearTimeout(placeDebounce);
    mapSuggestions.replaceChildren();
    if (
      !term ||
      term.includes("/") ||
      !scope ||
      !visible.has("map") ||
      !status?.desktop
    )
      return;
    const live = () =>
      n === placesEpoch &&
      visible.has("map") &&
      !document.hidden &&
      search.elements.region.value.trim() === term;
    const add = (caption, row, fn) => {
      const b = button(row.name, () => {
        if (live()) fn();
      });
      b.append(label("small", caption));
      mapSuggestions.append(b);
    };
    const text = term.toLowerCase();
    for (const person of (mapRadar?.people || [])
      .filter((p) => p.name?.toLowerCase().includes(text))
      .slice(0, 5)) {
      add(person.friend ? "Friend" : "Nearby", person, () =>
        showOnMap(radarPosition(person)),
      );
    }
    for (const place of places()
      .filter((p) => p.name?.toLowerCase().includes(text))
      .slice(0, 3)) {
      add("Saved", place, () => showOnMap({ ...place, region: place.name }));
    }
    placeDebounce = setTimeout(async () => {
      for (const action of ["landmarks", "history"]) {
        if (!live()) return;
        try {
          const result = await command("places", {
            action,
            category: "name",
            query: term,
            offset: 0,
          });
          if (!live()) return;
          for (const row of (result.rows || []).slice(0, 8)) {
            add(
              action === "history"
                ? "History"
                : row.favorite
                  ? "Favorite"
                  : "Landmark",
              row,
              () => locate(row, live),
            );
          }
        } catch {}
      }
    }, 300);
  }
  search.onreset = () => {
    clearTimeout(placeDebounce);
    placesEpoch++;
    mapSuggestions.replaceChildren();
  };
  search.elements.region.onkeydown = (e) => {
    if (e.key === "Escape" && mapSuggestions.childElementCount) {
      e.stopPropagation();
      search.reset();
    }
    if (e.key === "ArrowDown") {
      const first = byId("mapMatches").querySelector("button");
      if (first) {
        e.preventDefault();
        first.focus();
      }
    }
  };
  byId("mapMatches").onkeydown = (e) => {
    if (!["ArrowUp", "ArrowDown", "Escape"].includes(e.key)) return;
    e.preventDefault();
    e.stopPropagation();
    const rows = [...byId("mapMatches").querySelectorAll("button")];
    const i = rows.indexOf(e.target) + (e.key === "ArrowDown" ? 1 : -1);
    if (e.key === "Escape" || i < 0) search.elements.region.focus();
    else rows[Math.min(rows.length - 1, i)]?.focus();
  };

  // Native radar metadata augments anonymous scene dots. Keep the scene
  // fallback when the viewer is unavailable or a region crossing is pending.
  const mini = byId("miniMap");
  mini.innerHTML = `
    <canvas id="miniRadar" aria-label="Mini-map. Wheel to zoom, drag to pan, double-click for World Map." tabindex="0"></canvas>
    <span id="miniScale"></span>
    <div class="miniBar" role="group" aria-label="Mini-map controls">
      <button id="miniOut" aria-label="Zoom out" title="Zoom out">${art["minus"]}</button>
      <button id="miniIn" aria-label="Zoom in" title="Zoom in">${art["plus"]}</button>
      <button id="miniNorth" aria-label="North up" aria-pressed="true" title="North up">${art["compass-filled"]}</button>
      <button id="miniWorld" aria-label="World Map" title="World Map">${art["map"]}</button>
    </div>
    <button id="miniOptions" aria-controls="miniContext" aria-label="Mini-map options" aria-expanded="false" title="Mini-map options">${art["dots"]}</button>
    <div id="miniContext" role="group" aria-label="Mini-map actions" hidden>
      <label>Zoom <select id="miniZoom"><option value="">Custom</option><option value="32">Far</option><option value="128" selected>Medium</option><option value="256">Close</option><option value="1024">Very close</option></select></label>
      <div id="miniTarget" hidden></div>
      <label>Orientation <select id="miniOrientation" aria-label="Orientation"><option value="north">North up</option><option value="camera">Camera up</option></select></label>
      <label>Double-click <select id="miniClick"><option value="none">Nothing</option><option value="map">World Map</option><option value="teleport" selected>Teleport</option></select></label>
      <label><input type="checkbox" checked id="miniObjects"> Objects</label>
      <label><input type="checkbox" checked id="miniParcels"> Property lines</label>
      <label><input type="checkbox" id="miniSale"> Land for sale</label>
      <label><input type="checkbox" checked id="miniCollision"> Collision parcels</label>
      <label><input type="checkbox" checked id="miniRanges"> Chat ranges</label>
      <label><input type="checkbox" checked id="miniCenter"> Auto center</label>
      <label><input type="checkbox" id="miniLock"> Lock pan and zoom</label>
      <button id="miniReset">${art["current-location-filled"]}Recenter</button>
      <button id="miniOpen">${art["map"]}World Map</button>
    </div>
    <div id="miniHint" role="status" hidden></div>`;
  const radar = byId("miniRadar"),
    miniCtx = radar.getContext("2d"),
    miniMenu = byId("miniContext"),
    miniHint = byId("miniHint");
  let mapYaw = null;
  const heading = () =>
    typeof monitor === "undefined" ? null : (monitor.heading?.() ?? null);
  const mapView = () =>
    typeof monitor === "undefined" ? null : (monitor.mapView?.() ?? null);
  let miniData,
    miniFloor,
    miniImage,
    miniGrid,
    miniGridKey = "",
    miniReq;
  let miniScale = 128,
    miniPan = [0, 0],
    miniRotate = false,
    miniMarks = [],
    miniInverse,
    miniFrame,
    miniYaw,
    miniView,
    miniGlide,
    miniFollow = 0,
    miniFollowTime;
  const adjacent = new Map(),
    miniPointers = new Map();
  let blockMiniDouble = 0;
  let miniOpener, miniPopupFrame, miniAnchor;
  // CSS zoom can change after the last resize callback without changing
  // the anchor's CSS width. Follow the physical bounds only while open.
  function followMiniPopup() {
    if (miniMenu.hidden) return;
    const r = mini.getBoundingClientRect();
    if (
      !miniAnchor ||
      r.left !== miniAnchor.left ||
      r.top !== miniAnchor.top ||
      r.width !== miniAnchor.width ||
      r.height !== miniAnchor.height
    )
      positionMiniPopup();
    miniPopupFrame = requestAnimationFrame(followMiniPopup);
  }
  function positionMiniPopup() {
    if (miniMenu.hidden || !miniMenu.popover) return;
    // A top-layer popup inherits the floater's CSS zoom. Its fixed
    // coordinates are measured in unscaled CSS pixels relative to the
    // layout viewport, which can extend offscreen on a zoomed tablet.
    const r = mini.getBoundingClientRect(),
      v = window.visualViewport;
    miniAnchor = r;
    const x = (v?.offsetLeft || 0) + 6,
      y = (v?.offsetTop || 0) + 6;
    const w = Math.max(1, (v?.width || innerWidth) - 12),
      h = Math.max(1, (v?.height || innerHeight) - 12);
    const zoom = mini.currentCSSZoom || r.width / mini.offsetWidth || 1;
    // Keep controls readable at the chosen scale until even one row
    // would overflow. The rest of the menu scrolls vertically.
    const scale = Math.min(zoom, w / 170);
    miniMenu.style.zoom = String(scale / zoom);
    miniMenu.style.maxHeight = h / scale + "px";
    miniMenu.style.maxWidth = w / scale + "px";
    const { width, height } = miniMenu.getBoundingClientRect();
    const left =
      r.right + width + 4 <= x + w
        ? r.right + 4
        : r.left - width - 4 >= x
          ? r.left - width - 4
          : x + w - width;
    miniMenu.style.left =
      Math.max(x, Math.min(x + w - width, left)) / scale + "px";
    miniMenu.style.top =
      Math.max(y, Math.min(y + h - height, r.top + 28 * scale)) / scale + "px";
  }
  function miniPopup(show, opener = radar) {
    cancelAnimationFrame(miniPopupFrame);
    const restore = !show && miniMenu.contains(document.activeElement);
    if (!show) {
      if (miniMenu.popover) miniMenu.hidePopover();
      byId("miniTarget").replaceChildren();
    }
    miniMenu.hidden = !show;
    miniHint.hidden = true;
    byId("miniOptions").setAttribute("aria-expanded", show);
    if (!show) {
      if (restore) miniOpener?.focus({ preventScroll: true });
      miniOpener = null;
      return;
    }
    miniOpener = opener;
    miniMenu.scrollTop = 0;
    if (miniMenu.showPopover && miniMenu.isConnected) {
      miniMenu.popover = "manual";
      if (!miniMenu.matches(":popover-open")) miniMenu.showPopover();
      positionMiniPopup();
      miniPopupFrame = requestAnimationFrame(followMiniPopup);
    }
    const target = byId("miniTarget").querySelector("select,button:enabled");
    (
      target ||
      miniMenu.querySelector("select:enabled,button:enabled,input:enabled")
    )?.focus({ preventScroll: true });
  }
  new ResizeObserver(positionMiniPopup).observe(miniMenu);
  window.addEventListener("resize", positionMiniPopup);
  window.visualViewport?.addEventListener("resize", positionMiniPopup);
  window.visualViewport?.addEventListener("scroll", positionMiniPopup);
  document.addEventListener(
    "pointerdown",
    (e) => {
      if (!miniMenu.hidden && !mini.contains(e.target)) miniPopup(false);
    },
    true,
  );
  document.addEventListener("focusin", (e) => {
    if (
      !miniMenu.hidden &&
      e.target !== miniOpener &&
      !miniMenu.contains(e.target)
    )
      miniPopup(false);
  });
  function clearMini() {
    miniFollow = 0;
    miniFollowTime = null;
    for (const tile of adjacent.values()) {
      tile.request.abort();
      tile.image?.close();
    }
    adjacent.clear();
    miniReq?.abort();
    miniReq = null;
    miniImage?.close();
    miniImage = null;
    cancelAnimationFrame(miniFrame);
    miniFrame = miniView = miniGlide = null;
    miniMarks = [];
    miniData = miniFloor = miniInverse = miniGrid = null;
    miniPointers.clear();
    blockMiniDouble = 0;
    miniGridKey = "";
    miniPan = [0, 0];
    miniPopup(false);
    miniHint.textContent = "";
    miniCtx?.clearRect(0, 0, radar.width, radar.height);
  }
  function miniBackground(grid) {
    if (
      status?.phase !== "in_world" ||
      !validGrid(grid) ||
      miniGridKey === grid.join()
    )
      return;
    miniReq?.abort();
    miniImage?.close();
    miniImage = null;
    miniGridKey = grid.join();
    miniReq = new AbortController();
    const signal = miniReq.signal;
    fetchMapImage({ x: grid[0], y: grid[1], level: 1 }, signal)
      .then((image) => {
        if (signal.aborted) {
          image?.close();
          return;
        }
        miniImage = image;
        drawMini();
      })
      .catch(() => {});
  }
  function miniNeighbours() {
    const neighbours = (
      same(mapRadar?.grid, miniGrid) &&
      visible.has("minimap") &&
      !document.hidden
        ? mapRadar?.neighbours || []
        : []
    )
      .filter(
        (r) =>
          validGrid(r.grid) &&
          r.region &&
          !same(r.grid, miniGrid) &&
          r.grid.every((v, i) => Math.abs(v - miniGrid[i]) <= 1),
      )
      .slice(0, 8);
    for (const [key, tile] of adjacent) {
      if (
        neighbours.some(
          (n) => n.grid.join() === key && tile.region === n.region,
        )
      )
        continue;
      tile.request.abort();
      tile.image?.close();
      adjacent.delete(key);
    }
    // No unbounded tile fan-out on a region crossing. Keep at most the
    // eight connected neighbours and fetch two of those at a time.
    let active = Array.from(adjacent.values()).filter((t) => t.pending).length;
    for (const row of neighbours) {
      const key = row.grid.join();
      if (active >= 2) break;
      if (adjacent.has(key)) continue;
      const tile = { ...row, pending: true, request: new AbortController() };
      adjacent.set(key, tile);
      active++;
      const [x, y] = row.grid;
      fetchMapImage({ x, y, level: 1 }, tile.request.signal)
        .then((image) => {
          if (adjacent.get(key) !== tile) image?.close();
          else {
            tile.image = image;
            drawMini();
          }
        })
        .catch(() => {})
        .finally(() => {
          tile.pending = false;
          if (adjacent.get(key) === tile) miniNeighbours();
        });
    }
  }
  function miniTerrain(land) {
    if (!land?.side || !land?.cm?.length || land.side > 512) return null;
    const tile = document.createElement("canvas");
    tile.width = tile.height = land.side;
    const g = tile.getContext("2d"),
      img = g.createImageData(land.side, land.side);
    for (let y = 0; y < land.side; y++)
      for (let x = 0; x < land.side; x++) {
        const cm = land.cm[y * land.side + x];
        if (cm == null) continue;
        const h = Math.min(1, Math.max(0, (cm - 2000) / 4000));
        img.data.set(
          cm < 2000
            ? [34, 80, 107, 255]
            : [92 + 54 * h, 113 + 27 * h, 74 + 48 * h, 255],
          ((land.side - 1 - y) * land.side + x) * 4,
        );
      }
    g.putImageData(img, 0, 0);
    return tile;
  }
  function loadMini() {
    if (!scope || document.hidden || !visible.has("minimap")) return;
    const id = begin("minimap");
    async function read() {
      if (!active(id)) return;
      const region = status?.region;
      try {
        const scene = await command("scene");
        if (!active(id)) return;
        if (status?.region === region && scene?.origin?.length === 3) {
          miniGrid = status?.grid || regionMap?.here;
          miniData = {
            origin: scene.origin,
            land: scene.land,
            objects: (scene.objects || []).map(([pos, size, rot, avatar]) => ({
              pos,
              size,
              avatar,
            })),
          };
          miniBackground(miniGrid);
          miniNeighbours();
          miniFloor = miniImage ? null : miniTerrain(scene.land);
          drawMini();
        }
      } catch (e) {
        if (active(id)) {
          miniHint.textContent = e.message;
          miniHint.hidden = false;
        }
      }
      if (active(id)) id.timer = setTimeout(read, 1000);
    }
    read();
  }
  function miniZoomTo(value, pivot = [0, 0], shift = [0, 0], save = true) {
    if (!value || byId("miniLock").checked) return;
    const next = Math.min(4096, Math.max(32, value));
    miniPan = miniPan.map(
      (v, i) => shift[i] + pivot[i] + ((v - pivot[i]) * next) / miniScale,
    );
    miniScale = next;
    if (save) storeMapPrefs();
    drawMini();
  }
  function recenter() {
    if (
      miniPan.some(Boolean) &&
      !matchMedia("(prefers-reduced-motion: reduce)").matches
    )
      miniGlide = performance.now();
    else {
      miniGlide = null;
      miniPan = [0, 0];
    }
    drawMini();
  }
  function miniGo(position) {
    miniPopup(false);
    if (validGrid(miniGrid) && status?.region && position)
      showOnMap({ region: status.region, grid: miniGrid, position });
    else document.dispatchEvent(new CustomEvent("cypher-show-map"));
  }
  byId("miniOut").onclick = () => miniZoomTo(miniScale / 1.5);
  byId("miniIn").onclick = () => miniZoomTo(miniScale * 1.5);
  byId("miniWorld").onclick = byId("miniOpen").onclick = () =>
    miniGo(miniData?.origin);
  byId("miniNorth").onclick = () => {
    miniRotate = !miniRotate;
    storeMapPrefs();
    drawMini();
  };
  byId("miniOptions").onclick = () => {
    byId("miniTarget").hidden = true;
    miniPopup(miniMenu.hidden, byId("miniOptions"));
  };
  byId("miniReset").onclick = () => {
    miniPopup(false);
    recenter();
  };
  miniMenu.onchange = (e) => {
    if (e.target.id === "miniZoom") miniZoomTo(Number(e.target.value));
    if (e.target.id === "miniOrientation")
      miniRotate = e.target.value === "camera";
    if (e.target.id === "miniCenter") {
      if (e.target.checked) recenter();
      else miniGlide = null;
    }
    storeMapPrefs();
    drawMini();
  };
  function trackingMark(g, x, y, w, h, color, dz) {
    const dx = x - w / 2,
      dy = y - h / 2;
    const fraction = Math.min(
      1,
      (w / 2 - 13) / Math.max(0.01, Math.abs(dx)),
      (h / 2 - 13) / Math.max(0.01, Math.abs(dy)),
    );
    g.save();
    g.translate(w / 2 + dx * fraction, h / 2 + dy * fraction);
    g.lineWidth = 2.5;
    g.strokeStyle = color;
    g.fillStyle = color;
    g.beginPath();
    if (fraction < 1) {
      g.rotate(Math.atan2(dy, dx));
      g.moveTo(9, 0);
      g.lineTo(-5, -6);
      g.lineTo(-3, 0);
      g.lineTo(-5, 6);
      g.closePath();
      g.fill();
    } else {
      g.arc(0, 0, 8, 0, 2 * Math.PI);
      g.stroke();
      if (Math.abs(dz) > 7) {
        const dir = dz > 0 ? -1 : 1;
        g.beginPath();
        g.moveTo(-4, dir * 10);
        g.lineTo(0, dir * 14);
        g.lineTo(4, dir * 10);
        g.stroke();
      }
    }
    g.restore();
  }
  const worldContext = label("div", "", "ctlGlass mapContext");
  worldContext.hidden = true;
  map.append(worldContext);
  let contextOwner = null;
  function hideContext(restore = false) {
    const source = contextOwner;
    contextOwner = null;
    worldContext.hidden = true;
    if (restore && source?.isConnected) source.focus({ preventScroll: true });
  }
  function positionContext(x, y, source) {
    worldContext.setAttribute("role", "menu");
    const entries = worldContext.querySelectorAll("button");
    if (!entries.length) return hideContext();
    for (const b of entries) b.setAttribute("role", "menuitem");
    contextOwner = source;
    worldContext.hidden = false;
    byId("mapTip").hidden = true;
    worldContext.style.left =
      Math.max(3, Math.min(map.clientWidth - worldContext.offsetWidth - 4, x)) +
      "px";
    worldContext.style.top =
      Math.max(
        3,
        Math.min(map.clientHeight - worldContext.offsetHeight - 4, y),
      ) + "px";
    entries[0].focus({ preventScroll: true });
  }
  worldContext.addEventListener("focusout", (e) => {
    if (!worldContext.contains(e.relatedTarget)) hideContext();
  });
  worldContext.onkeydown = (e) => {
    const entries = [...worldContext.querySelectorAll("button:enabled")];
    const index = entries.indexOf(e.target);
    let next = index;
    if (e.key === "ArrowUp") next--;
    else if (e.key === "ArrowDown") next++;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = entries.length - 1;
    else return;
    e.preventDefault();
    e.stopPropagation();
    entries[(next + entries.length) % entries.length]?.focus();
  };
  document.addEventListener(
    "pointerdown",
    (e) => {
      if (!worldContext.contains(e.target)) hideContext();
    },
    true,
  );
  map.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !worldContext.hidden) {
      e.preventDefault();
      e.stopPropagation();
      hideContext(true);
    }
  });
  canvas.oncontextmenu = (e) => {
    e.preventDefault();
    if (!regionMap || !scope) return;
    const r = canvas.getBoundingClientRect();
    const x = ((e.clientX - r.left) * canvas.clientWidth) / r.width,
      y = ((e.clientY - r.top) * canvas.clientHeight) / r.height;
    const p = camera
      .sync(
        canvas.clientWidth,
        canvas.clientHeight,
        center.map((v) => v + 0.5),
      )
      .pick(x, y);
    const hit = markerAt(x, y),
      cell = p?.map(Math.floor),
      region = regionMap.cells.find((row) => same(row.grid, cell));
    const point =
      hit?.location ||
      (region?.allowed
        ? {
            region: region.name,
            grid: region.grid,
            position: hit?.position || [
              bounded(256 * (p[0] - cell[0]), 255),
              bounded(256 * (p[1] - cell[1]), 255),
              30,
            ],
          }
        : null);
    worldContext.replaceChildren();
    navigationRows(worldContext, point, hit?.person, hideContext);
    worldContext.append(
      button("Show my location", () => {
        hideContext();
        byId("mapHere").click();
      }),
    );
    positionContext(x, y, canvas);
  };
  function miniHits(p) {
    // Match ui/minimap.rs PICK_SCALE and its nearest-avatar hover.
    const distance = (m) => Math.hypot(m.x - p[0], m.y - p[1]);
    return miniMarks
      .filter((m) => distance(m) < m.radius * 3)
      .sort((a, b) => distance(a) - distance(b));
  }
  function miniPoint(p) {
    const point = miniInverse?.(...p);
    if (
      !point ||
      !validGrid(miniGrid) ||
      !status?.region ||
      !same(status.grid, miniGrid)
    )
      return;
    const [x, y] = point,
      land = miniData?.land;
    if (!point.every(Number.isFinite)) return;
    if (!(x >= 0 && x < 256 && y >= 0 && y < 256)) {
      const dx = Math.floor(x / 256),
        dy = Math.floor(y / 256);
      const tile = adjacent.get([miniGrid[0] + dx, miniGrid[1] + dy].join());
      if (!tile?.image) return;
      return {
        grid: tile.grid,
        region: tile.region,
        position: [
          Math.floor(x - dx * 256),
          Math.floor(y - dy * 256),
          Math.floor(point[2]),
        ],
      };
    }
    if (land?.step && land.cm) {
      const i = Math.floor((x - land.x) / land.step),
        j = Math.floor((y - land.y) / land.step);
      const cm = land.cm[j * land.side + i];
      if (
        i >= 0 &&
        i < land.side &&
        j >= 0 &&
        j < land.side &&
        Number.isFinite(cm)
      )
        point[2] = Math.max(cm / 100, mapRadar?.water ?? 20) + 1;
    }
    return {
      grid: miniGrid,
      region: status.region,
      position: point.map(Math.floor),
    };
  }
  // Use People’s privacy-checked resident handle. Never reuse a previous
  // menu's rights, or move the camera after a crossing or floater close.
  async function zoomResident(id, tool) {
    const owner = scope;
    const epoch = radarEpoch;
    const current = () =>
      owner &&
      owner === scope &&
      epoch === radarEpoch &&
      !document.hidden &&
      visible.has(tool) &&
      liveSighting(id);
    if (!current()) return notice("Resident is no longer on radar.");
    try {
      const state = await command("social", {
        action: "contact_detail",
        target: id,
      });
      if (!current()) return;
      if (!state.zoom || !state.resident)
        return notice("This resident is outside camera range.");
      await command("social", {
        action: "zoom",
        target: id,
        changes: { handle: state.resident },
      });
    } catch {
      if (current()) notice("Could not focus on this resident.");
    }
  }
  function navigationRows(menu, place, person, close, choices = []) {
    const key = scope;
    const add = (title, run) =>
      menu.append(
        button(title, () => {
          close();
          if (scope === key && key) run();
        }),
      );
    if (person?.id) {
      if (choices.length > 1) {
        const residents = label("select");
        residents.setAttribute("aria-label", "Residents under pointer");
        choices.forEach((r, i) => {
          residents.append(
            new Option(
              r.name || "Resident",
              String(i),
              false,
              r.id === person.id,
            ),
          );
        });
        residents.onchange = (e) => {
          e.stopPropagation();
          if (scope !== key) return;
          const next = choices[residents.selectedIndex];
          if (!next || !liveSighting(next.id)) return close();
          menu.replaceChildren();
          navigationRows(menu, place, next, close, choices);
          menu.querySelector("select")?.focus({ preventScroll: true });
        };
        menu.append(residents);
      } else menu.append(label("strong", person.name || "Resident"));
      if (person.id !== trackedPerson?.id)
        add("Track resident", () => trackResident(person.id));
      add("Zoom in", () =>
        zoomResident(person.id, menu === worldContext ? "map" : "minimap"),
      );
      add("View profile", () =>
        document.dispatchEvent(
          new CustomEvent("cypher-resident-profile", {
            detail: { id: person.id },
          }),
        ),
      );
      add("IM", () =>
        document.dispatchEvent(
          new CustomEvent("cypher-im", {
            detail: { name: person.name, id: person.id },
          }),
        ),
      );
    }
    if (place) {
      add("Show on map", () => showOnMap(place));
      add("Track location", () => {
        select({ grid: place.grid, name: place.region }, place.position);
        if (visible.has("map")) {
          center = place.grid;
          query = "";
          search.reset();
          openMap();
        }
      });
      add("Add waypoint", () => {
        document.dispatchEvent(
          new CustomEvent("cypher-waypoint", { detail: place }),
        );
        openTool("pathing");
      });
      add("Teleport…", () => teleportFromMap(place));
    }
    if (selected && !followsAvatar) add("Stop tracking", () => select(null));
    menu.hidden = !menu.childElementCount;
  }
  async function teleportFromMap(
    place,
    isCurrent = () => visible.has("minimap") || visible.has("map"),
  ) {
    if (!place || !scope) return;
    const key = scope;
    const position = place.position.map((v, i) =>
      bounded(v, i === 2 ? 4096 : 255),
    );
    if (!position.every(Number.isFinite)) return;
    try {
      const data = await command("map", {
        center: place.grid,
        query: "",
        refresh: true,
      });
      if (scope !== key || !isCurrent()) return;
      const cell = data.cells.find(
        (r) => same(r.grid, place.grid) && r.name === place.region && r.allowed,
      );
      if (!cell) {
        showOnMap(place);
        notice("Check the destination on World Map.");
        return;
      }
      if (
        !window.confirm(
          "Teleport to " + place.region + " (" + position.join(", ") + ")?",
        )
      )
        return;
      perform(
        "teleport",
        { region: place.region, center: place.grid, position },
        "Teleport requested.",
      );
    } catch (e) {
      if (key === scope) notice(e.message);
    }
  }
  mini.oncontextmenu = (e) => {
    e.preventDefault();
    if (e.target === radar) miniActions(miniPointer(e));
  };
  function miniActions(p) {
    const menu = byId("miniTarget");
    menu.replaceChildren();
    const people = miniHits(p)
      .map((hit) => hit.person)
      .filter((person) => person?.id);
    navigationRows(
      menu,
      miniPoint(p),
      people[0],
      () => miniPopup(false),
      people,
    );
    miniPopup(true);
  }
  mini.onkeydown = (e) => {
    if (
      e.defaultPrevented ||
      e.isComposing ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey
    )
      return;
    if (e.key === "Escape" && !miniMenu.hidden) {
      miniPopup(false);
    } else if (e.target !== radar) return;
    else if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
      miniActions([radar.clientWidth / 2, radar.clientHeight / 2]);
    } else if (!miniMenu.hidden) return;
    else if (["-", "=", "+"].includes(e.key))
      miniZoomTo(miniScale * (e.key === "-" ? 1 / 1.5 : 1.5));
    else if (e.key === "Home") recenter();
    else if (
      ["ArrowUp", "ArrowDown", "ArrowRight", "ArrowLeft"].includes(e.key)
    ) {
      if (!byId("miniLock").checked) {
        const axis = e.key === "ArrowLeft" || e.key === "ArrowRight" ? 0 : 1;
        miniPan[axis] +=
          (e.key === "ArrowLeft" || e.key === "ArrowUp" ? 1 : -1) *
          (e.shiftKey ? 8 : 32);
        miniGlide = null;
        drawMini();
      }
    } else return;
    e.preventDefault();
    e.stopPropagation();
  };
  radar.onkeyup = (e) => {
    if (e.key.startsWith("Arrow") && byId("miniCenter").checked) recenter();
  };
  function miniPointer(e) {
    const b = radar.getBoundingClientRect();
    return [
      ((e.clientX - b.left) / b.width) * radar.clientWidth,
      ((e.clientY - b.top) / b.height) * radar.clientHeight,
    ];
  }
  radar.onwheel = (e) => {
    e.preventDefault();
    const [x, y] = miniPointer(e);
    miniZoomTo(
      miniScale *
        1.04 **
          (-e.deltaY *
            (e.deltaMode === 1
              ? 1
              : e.deltaMode === 2
                ? radar.clientHeight / 50
                : 1 / 50)),
      byId("miniCenter").checked
        ? [0, 0]
        : [x - radar.clientWidth / 2, y - radar.clientHeight / 2],
    );
  };
  radar.onpointerdown = (e) => {
    if (e.button !== 0) return;
    miniPopup(false);
    miniGlide = null;
    if (byId("miniLock").checked) return;
    if (miniPointers.size >= 2) return;
    radar.setPointerCapture(e.pointerId);
    const p = miniPointer(e);
    miniPointers.set(e.pointerId, { start: p, point: p, moved: false });
    if (miniPointers.size === 2)
      for (const pointer of miniPointers.values()) pointer.moved = true;
  };
  radar.onpointermove = (e) => {
    const p = miniPointer(e);
    const active = miniPointers.get(e.pointerId);
    if (active) {
      if (byId("miniLock").checked) return;
      const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
      if (!active.moved && dist(p, active.start) < 3) return;
      active.moved = true;
      const previous = active.point;
      active.point = p;
      const delta = p.map((v, i) => v - previous[i]);
      if (miniPointers.size === 2) {
        const other = [...miniPointers.values()].find(
          (pointer) => pointer !== active,
        ).point;
        const factor =
          Math.max(6, dist(p, other)) / Math.max(6, dist(previous, other));
        // Pivot around the old midpoint, then translate to the new one.
        const pivot = previous.map(
          (v, i) =>
            (v +
              other[i] -
              (i === 0 ? radar.clientWidth : radar.clientHeight)) /
            2,
        );
        miniZoomTo(
          miniScale * factor,
          pivot,
          delta.map((v) => v / 2),
          false,
        );
      } else {
        miniPan = miniPan.map((v, i) => v + delta[i]);
        drawMini();
      }
      return;
    }
    const hit = miniHits(p)[0],
      here = miniPoint(p);
    miniHint.hidden = !miniMenu.hidden || (!hit && !here);
    if (hit) miniHint.textContent = hit.description;
    else if (here)
      miniHint.textContent = here.region + " · " + here.position.join(", ");
  };
  radar.onpointerleave = () => {
    miniHint.hidden = true;
  };
  function endMiniDrag(e) {
    const pointer = miniPointers.get(e.pointerId);
    if (!pointer) return;
    if (miniPointers.size === 2) {
      storeMapPrefs();
      // A two-finger gesture must never trigger a double-click teleport.
      blockMiniDouble = performance.now() + 500;
    }
    miniPointers.delete(e.pointerId);
    if (
      !miniPointers.size &&
      byId("miniCenter").checked &&
      miniPan.some(Boolean)
    )
      recenter();
  }
  radar.onlostpointercapture = radar.onpointercancel = endMiniDrag;
  radar.ondblclick = (e) => {
    if (e.button !== 0 || performance.now() < blockMiniDouble) return;
    const p = miniPoint(miniPointer(e)),
      action = byId("miniClick").value;
    if (action === "map") {
      if (p) showOnMap(p);
      else miniGo();
    }
    if (action === "teleport" && p) teleportFromMap(p);
  };

  // The scene updates once a second. A streamed camera or local preview
  // moves independently. Only repaint for changed rays, heading or pan.
  function trackMini(now = performance.now()) {
    miniFrame = null;
    if (!miniData || document.hidden || !visible.has("minimap")) return;
    const yaw = heading(),
      view = mapView();
    let dirty = yaw !== miniYaw;
    // ui/minimap.rs::eased_follow. Orbit is still centred on the avatar.
    const target =
      view && same(miniGrid, mapRadar?.grid) && mapRadar.detached ? 1 : 0;
    if (miniFollow !== target) {
      const dt = Math.max(0, now - (miniFollowTime ?? now));
      const next = target + (miniFollow - target) * 2 ** (-dt / 100);
      miniFollow = Math.abs(target - next) < 0.002 ? target : next;
      dirty = true;
    }
    miniFollowTime = now;
    if (view !== miniView) {
      dirty ||=
        !view ||
        !miniView ||
        view[0][0] !== miniView[0][0] ||
        view[0][1] !== miniView[0][1] ||
        view[0][2] !== miniView[0][2] ||
        Math.abs(Math.hypot(...view[2]) - Math.hypot(...miniView[2])) > 1e-5;
      miniView = view;
    }
    if (miniGlide != null) {
      // Same 100 ms half-life as ui/minimap.rs, including a one-shot
      // recenter while the automatic mode is off.
      const k = 2 ** (-Math.max(0, now - miniGlide) / 100);
      miniPan = miniPan.map((v) => (Math.abs(v * k) < 0.5 ? 0 : v * k));
      dirty = true;
      miniGlide = miniPan.some(Boolean) ? now : null;
    }
    if (dirty) drawMini();
    else if (yaw !== null || miniGlide != null)
      miniFrame = requestAnimationFrame(trackMini);
  }

  function drawMini() {
    if (
      !visible.has("minimap") ||
      document.hidden ||
      !miniCtx ||
      !miniData ||
      !radar.clientWidth ||
      !radar.clientHeight
    )
      return;
    const g = miniCtx,
      w = radar.clientWidth,
      h = radar.clientHeight,
      ratio = Math.min(2, devicePixelRatio);
    if (
      radar.width !== Math.round(w * ratio) ||
      radar.height !== Math.round(h * ratio)
    ) {
      radar.width = Math.round(w * ratio);
      radar.height = Math.round(h * ratio);
    }
    const yaw = heading(),
      rot = miniRotate && yaw !== null ? -yaw : 0;
    miniYaw = yaw;
    miniView = mapView();
    if (!miniFrame && (yaw !== null || miniGlide != null))
      miniFrame = requestAnimationFrame(trackMini);
    const { origin, objects, land } = miniData;
    const cos = Math.cos(rot),
      sin = Math.sin(rot),
      ppm = miniScale / 256;
    const cameraXY = miniView?.[0] ?? origin;
    const eyeZ = Number.isFinite(cameraXY[2]) ? cameraXY[2] : origin[2];
    const dx = (cameraXY[0] - origin[0]) * miniFollow,
      dy = (cameraXY[1] - origin[1]) * miniFollow;
    const cx = w / 2 + miniPan[0] - ppm * (dx * cos + dy * sin),
      cy = h / 2 + miniPan[1] - ppm * (dx * sin - dy * cos);
    const at = ([x, y]) => [
      cx + ppm * ((x - origin[0]) * cos + (y - origin[1]) * sin),
      cy + ppm * ((x - origin[0]) * sin - (y - origin[1]) * cos),
    ];
    miniInverse = (x, y) => [
      origin[0] + ((x - cx) * cos + (y - cy) * sin) / ppm,
      origin[1] + ((x - cx) * sin - (y - cy) * cos) / ppm,
      origin[2],
    ];
    const style = getComputedStyle(mini);
    const color = (key) => style.getPropertyValue("--" + key);
    const circle = (x, y, r) => {
      g.beginPath();
      g.arc(x, y, r, 0, 2 * Math.PI);
    };
    g.setTransform(ratio, 0, 0, ratio, 0, 0);
    // The Mini-map preference controls the surface behind the terrain.
    g.clearRect(0, 0, w, h);
    g.save();
    g.translate(cx, cy);
    g.rotate(rot);
    g.scale(ppm, ppm);
    g.translate(-origin[0], origin[1]);
    for (const tile of adjacent.values()) {
      if (!tile.image || !same(miniGrid, mapRadar?.grid)) continue;
      const x = (tile.grid[0] - miniGrid[0]) * 256,
        y = (miniGrid[1] - tile.grid[1] - 1) * 256;
      g.drawImage(tile.image, x, y, 256, 256);
      g.fillStyle = "rgba(0,0,0,.24)";
      g.fillRect(x, y, 256, 256);
    }
    if (miniImage) g.drawImage(miniImage, 0, -256, 256, 256);
    else if (miniFloor) {
      const side = land.step * land.side;
      g.drawImage(miniFloor, land.x, -land.y - side, side, side);
    }
    g.fillStyle = "rgba(0,0,0,.2)";
    g.fillRect(0, -256, 256, 256);
    g.strokeStyle = "rgba(255,255,255,.35)";
    g.lineWidth = 1 / ppm;
    g.strokeRect(0, -256, 256, 256);
    if (
      byId("miniParcels").checked &&
      same(mapRadar?.grid, miniGrid) &&
      mapRadar?.parcels
    ) {
      const sale = byId("miniSale").checked,
        collision = byId("miniCollision").checked;
      g.beginPath();
      for (const [i, b] of mapRadar.parcels) {
        const x = (i % 64) * 4,
          y = -Math.floor(i / 64) * 4;
        if ((sale && (b & 7) >= 4) || (collision && b & 8)) {
          g.fillStyle =
            sale && (b & 7) >= 4
              ? (b & 7) === 4
                ? "rgba(255,255,128,.75)"
                : "rgba(165,77,255,.7)"
              : "rgba(245,46,60,.38)";
          g.fillRect(x, y - 4, 4, 4);
        }
        if (b & 128) {
          g.moveTo(x, y);
          g.lineTo(x + 4, y);
        }
        if (b & 64) {
          g.moveTo(x, y);
          g.lineTo(x, y - 4);
        }
      }
      g.lineWidth = 1 / ppm;
      g.strokeStyle = "rgba(255,255,255,.55)";
      g.stroke();
    }
    if (byId("miniObjects").checked) {
      g.fillStyle = "rgba(190,205,196,.62)";
      for (const { pos, size, avatar } of objects) {
        if (avatar) continue;
        const sx = Math.max(1 / ppm, size[0]),
          sy = Math.max(1 / ppm, size[1]);
        g.fillRect(pos[0] - sx / 2, -pos[1] - sy / 2, sx, sy);
      }
    }
    g.restore();
    if (yaw !== null) {
      // app.rs delivers a region-local eye and a right axis whose length
      // is tan(horizontal FOV / 2). Use the preview's projection otherwise.
      const [x, y] = miniView ? at(miniView[0]) : [cx, cy];
      const viewport = miniView ? null : byId("scene")?.querySelector("canvas");
      const fov = miniView
        ? Math.atan(Math.hypot(...miniView[2]))
        : viewport?.height
          ? Math.atan(viewport.width / viewport.height / 1.8)
          : 0.65;
      const half = Math.min(Math.PI * 0.475, Math.max(0.05, fov));
      const far = byId("native-draw_distance");
      const distance =
        miniView &&
        far?.hasAttribute("aria-valuetext") &&
        !far.closest(".prefRow")?.hidden
          ? far.valueAsNumber
          : 80;
      const farClip =
        miniView && same(miniGrid, mapRadar?.grid) && mapRadar.distance > 0
          ? mapRadar.distance
          : distance;
      const range = farClip * ppm;
      const angle = yaw + rot - Math.PI / 2;
      // ui/minimap.rs::draw_cone, underneath the radar marks.
      const tint = "color-mix(in srgb, " + color("accent") + " 40%, white)";
      const fade = g.createRadialGradient(x, y, 0, x, y, range);
      fade.addColorStop(0, "color-mix(in srgb, " + tint + " 26%, transparent)");
      fade.addColorStop(1, "color-mix(in srgb, " + tint + " 5%, transparent)");
      g.save();
      g.beginPath();
      g.moveTo(x, y);
      g.arc(x, y, range, angle - half, angle + half);
      g.closePath();
      g.fillStyle = fade;
      g.fill();
      g.beginPath();
      for (const a of [angle - half, angle + half]) {
        g.moveTo(x, y);
        g.lineTo(x + Math.cos(a) * range, y + Math.sin(a) * range);
      }
      g.strokeStyle = tint;
      g.globalAlpha = 0.4;
      g.lineWidth = 1;
      g.stroke();
      if (miniFollow > 0.002) {
        g.globalAlpha = miniFollow;
        circle(x, y, 8.5);
        g.fillStyle = color("card");
        g.fill();
        drawMarker(g, x, y, "camera", color("text"), color("card"));
      }
      g.restore();
    }
    if (byId("miniRanges").checked) {
      for (const [m, tint] of [
        [10, "#6cc24a"],
        [20, "#6cc24a"],
        [100, "#e0661a"],
      ]) {
        circle(cx, cy, m * ppm);
        g.strokeStyle = tint;
        g.lineWidth = 1;
        g.stroke();
      }
    }
    miniMarks = [];
    const radius = Math.max(3.5, 0.75 * ppm);
    function mark(x, y, r, dz, col) {
      g.beginPath();
      if (Math.abs(dz) > 7) {
        const dir = dz > 0 ? -1 : 1;
        g.moveTo(x - r, y - dir * r * 0.65);
        g.lineTo(x, y + dir * r * 0.65);
        g.lineTo(x + r, y - dir * r * 0.65);
        g.lineCap = "round";
        g.lineJoin = "round";
        g.strokeStyle = color("ink");
        g.lineWidth = 5;
        g.stroke();
        g.strokeStyle = col;
        g.lineWidth = 3;
        g.stroke();
      } else {
        circle(x, y, r);
        g.strokeStyle = color("ink");
        g.lineWidth = 3.5;
        g.stroke();
        g.strokeStyle = "white";
        g.lineWidth = 1.4;
        g.stroke();
        g.fillStyle = col;
        g.fill();
      }
    }
    const sightings =
      same(mapRadar?.grid, miniGrid) && mapRadar.people.length
        ? mapRadar.people.map((person) => ({
            pos: person.position,
            avatar: true,
            person,
          }))
        : objects;
    for (const { pos, avatar, person } of sightings) {
      if (!avatar) continue;
      // Native Mini-map measures range from us but height from the eye.
      // An unknown coarse altitude means above 1020 m, never Z=0.
      const [x, y] = at(pos),
        known = person?.altitude !== false;
      const dz = known ? pos[2] - eyeZ : eyeZ < 1020 ? Infinity : 0;
      const metres = Math.hypot(
        pos[0] - origin[0],
        pos[1] - origin[1],
        known ? pos[2] - origin[2] : 0,
      );
      miniMarks.push({
        x,
        y,
        radius,
        person,
        description:
          [
            person?.name || "Avatar",
            person?.friend ? "Friend" : null,
            person?.typing ? "Typing" : person?.sitting ? "Sitting" : null,
          ]
            .filter(Boolean)
            .join(" · ") +
          " · " +
          metres.toFixed(2) +
          " m" +
          (!known
            ? " · Altitude unknown"
            : Math.abs(dz) > 7
              ? " · " +
                Math.round(Math.abs(dz)) +
                " m " +
                (dz > 0 ? "above" : "below")
              : ""),
      });
      mark(x, y, radius, dz, person?.friend ? color("accent") : "#4ade80");
    }
    if (
      selected &&
      !followsAvatar &&
      validGrid(miniGrid) &&
      validGrid(selected.grid) &&
      position().every(Number.isFinite)
    ) {
      const p = position();
      const [x, y] = at([
        p[0] + 256 * (selected.grid[0] - miniGrid[0]),
        p[1] + 256 * (selected.grid[1] - miniGrid[1]),
      ]);
      const trackHeight =
        trackedPerson && liveSighting(trackedPerson.id)?.altitude === false
          ? 0
          : p[2] - eyeZ;
      trackingMark(g, x, y, w, h, color("bad"), trackHeight);
    }
    const selfOutside =
      miniFollow > 0 &&
      (cx < -radius || cy < -radius || cx > w + radius || cy > h + radius);
    if (selfOutside) trackingMark(g, cx, cy, w, h, color("accent"), 0);
    if (yaw !== null && !selfOutside) {
      g.save();
      g.translate(cx, cy);
      g.rotate(yaw + rot);
      g.beginPath();
      g.moveTo(0, -radius - 8);
      g.lineTo(-4, -radius);
      g.lineTo(4, -radius);
      g.closePath();
      g.fillStyle = color("accent");
      g.fill();
      g.restore();
    }
    if (!selfOutside) mark(cx, cy, radius + 1, 0, color("accent"));
    g.font = "500 12px " + style.fontFamily;
    g.textAlign = "center";
    g.textBaseline = "middle";
    const fine = Math.min(w, h) >= 300;
    for (const [i, label] of [
      "N",
      "NE",
      "E",
      "SE",
      "S",
      "SW",
      "W",
      "NW",
    ].entries()) {
      if (i % 2 && !fine) continue;
      const angle = (i * Math.PI) / 4 + rot;
      const dx = Math.sin(angle),
        dy = -Math.cos(angle);
      const t = Math.min(
        (w / 2 - 12) / Math.abs(dx),
        (h / 2 - 12) / Math.abs(dy),
      );
      let x = w / 2 + t * dx,
        y = h / 2 + t * dy;
      if (y < 34 && x > w - 34) x = w - 44;
      if (y > h - 30 && (x < 72 || x > w - 112)) y = h - 42;
      if (i === 0) {
        g.fillStyle = color("card");
        g.fillRect(x - 9, y - 9, 18, 18);
      }
      g.lineWidth = 2;
      g.strokeStyle = color("ink");
      g.strokeText(label, x, y);
      g.fillStyle = i === 0 ? color("text") : "rgba(255,255,255,.75)";
      g.fillText(label, x, y);
    }
    const reach = 36 / ppm,
      base = 10 ** Math.floor(Math.log10(reach));
    const metres = base * (reach >= base * 5 ? 5 : reach >= base * 2 ? 2 : 1);
    byId("miniScale").style.setProperty("--mini-width", metres * ppm + "px");
    byId("miniScale").textContent = metres + " m";
    const locked = byId("miniLock").checked;
    byId("miniZoom").disabled = locked;
    byId("miniSale").disabled = byId("miniCollision").disabled =
      !byId("miniParcels").checked;
    byId("miniOut").disabled = locked || miniScale <= 32;
    byId("miniIn").disabled = locked || miniScale >= 4096;
    byId("miniZoom").value = [32, 128, 256, 1024].includes(miniScale)
      ? String(miniScale)
      : "";
    byId("miniOrientation").disabled = byId("miniNorth").disabled =
      yaw === null;
    byId("miniOrientation").value =
      miniRotate && yaw !== null ? "camera" : "north";
    byId("miniNorth").title =
      yaw === null ? "Camera rotation requires a viewport" : "North up";
    byId("miniNorth").setAttribute("aria-pressed", !miniRotate || yaw === null);
    radar.setAttribute(
      "aria-label",
      "Mini-map · " +
        miniMarks.length +
        " nearby avatar" +
        (miniMarks.length === 1 ? "" : "s"),
    );
  }
  new ResizeObserver(drawMini).observe(radar);

  // Cypher ui/inventory/aurora.rs and its toolbar, breadcrumb, history,
  // sidebar, details and gallery. The viewer resolves expiring row tokens,
  // never a browser-supplied asset ID or cached permission mask.
  inventory.innerHTML = `
    <div class="ctlBar invNavigation">
      <button id="invBack" title="Back (Alt+Left)" aria-label="Back">${art["arrow-left"]}</button>
      <button id="invForward" title="Forward (Alt+Right)" aria-label="Forward">${art["arrow-right"]}</button>
      <button id="invParent" title="Up (Alt+Up)" aria-label="Up">${art["arrow-up"]}</button>
      <button id="invRoot" title="My Inventory" aria-label="My Inventory">${art["home-filled"]}</button>
      <nav id="invPath" aria-label="Current folder" title="Click an empty area to type a folder path"></nav>
      <input id="invPathEdit" type="text" aria-label="Folder path" maxlength="1024" autocomplete="off" hidden>
      <div id="invPathOptions" class="invPopup" hidden></div>
      <button id="invFilter" aria-expanded="false" title="Filters" aria-label="Filters">${art["adjustments-horizontal-filled"]}<span>Filters</span></button>
      <button id="invDetail" aria-pressed="false" title="Details" aria-label="Details">${art["layout-sidebar-right-filled"]}</button>
      <button id="invView" aria-expanded="false" title="View" aria-label="View">${art["list-filled"]}</button>
      <button id="invSort" aria-expanded="false" title="Sort" aria-label="Sort">${art["arrows-sort"]}</button>
      <button id="invRefresh" title="Reload folder (F5)" aria-label="Refresh">${art["refresh"]}</button>
    </div>
    <div class="invPopup" id="invViews" hidden>
      <button value="list">${art["list-filled"]}List</button>
      <button value="gallery">${art["layout-grid-filled"]}Gallery</button>
      <button value="combination">${art["layout-board-split-filled"]}Combination</button>
      <button value="compact">${art["columns-3-filled"]}Compact</button>
      <button value="tiles">${art["layout-cards-filled"]}Tiles</button>
      <label><input id="invPerFolder" type="checkbox">Remember view per folder</label>
      <label><input id="invHoverTips" type="checkbox">Show item tooltips</label>
      <label><input id="invShowFavorites" type="checkbox">Show Favorites filter</label>
      <label>Group by<select id="invGroup"><option value="none">None</option><option value="kind">Type</option><option value="created_at">Acquired</option></select></label>
      <label>Tile size<select id="invTileSize"><option value="96">Small</option><option value="128">Medium</option><option value="192">Large</option></select></label>
    </div>
    <div class="invPopup" id="invSorts" hidden>
      <button value="name">By name</button>
      <button value="kind">By type</button>
      <button value="created_at">By date</button>
      <label><input id="invReverse" type="checkbox">Descending</label>
      <label><input id="invFirst" type="checkbox" checked>Folders first</label>
      <label><input id="invFoldersByName" type="checkbox" checked>Always sort folders by name</label>
    </div>
    <div id="invStrip" role="group" aria-label="Inventory tabs" hidden></div>
    <div id="invTabs" class="ctlTabs" role="group" aria-label="Inventory views" hidden>
      <button value="folder" aria-pressed="true">Folders</button>
      <button value="search" title="Search personal originals loaded by the viewer">All items</button>
      <button value="recent" title="Recently acquired items">Recent</button>
      <button value="worn" title="Worn clothing, body parts and attachments">Worn</button>
    </div>
    <div class="ctlBar invSearchBar">
      <button id="invPane" title="Folders" aria-label="Folders" aria-controls="invTree" aria-expanded="false">${art["folder-filled"]}</button>
      <input id="invSearch" type="search" maxlength="96" placeholder="Search this folder by name" aria-label="Search this folder by name" title="Find (Ctrl+F)">
      <button id="invFavorite" title="Favorites in this folder" aria-label="Favorites in this folder" aria-pressed="false">${art["star-filled"]}</button>
      <button id="invSelect" title="Select multiple entries" aria-label="Select multiple entries" aria-pressed="false">${art["stack-2-filled"]}</button>
      <button id="invAdvanced" title="Advanced search" aria-label="Advanced search" aria-expanded="false">${art["filters-filled"]}</button>
    </div>
    <div id="invSelection" class="ctlBar" hidden>
      <button id="invAll" title="Select all on this page (Ctrl+A)">All</button>
      <button id="invInvert" title="Invert selection (Ctrl+Shift+A)">Invert</button>
      <button id="invNone">None</button>
      <button id="invCompare">Properties</button>
      <button id="invSelectDone">Done</button>
    </div>
    <div id="invClipboard" class="ctlBar" hidden>
      <span class="ctlFill"></span>
      <button id="invPaste" title="Move to this folder (Ctrl+V)">Paste</button>
      <button id="invCancelCut" title="Cancel cut" aria-label="Cancel cut">${art.x}</button>
    </div>
    <div id="invFilters" class="ctlBar" hidden>
      <select id="invType" aria-label="Type"><option value="">All types</option></select>
      <select id="invField" aria-label="Search in"><option value="name">Name</option><option value="description">Description</option><option value="both">Name or description</option><option value="folder">Folder name</option></select>
      <select id="invMatch" aria-label="Search match"><option value="contains">Quick search</option><option value="literal">Contains literally</option><option value="word">Whole word</option><option value="starts">Starts with</option><option value="ends">Ends with</option><option value="exact">Is exactly</option><option value="pattern">Pattern (* ?)</option><option value="number">Ends in a number</option><option value="version">Has a version</option><option value="similar">Similar name</option></select>
      <select id="invAge" aria-label="Acquired"><option value="">Any date</option><option value="1">Today</option><option value="7">Last 7 days</option><option value="30">Last 30 days</option></select>
      <select id="invCreator" aria-label="Creator"><option value="">Any creator</option><option value="self">Created by me</option><option value="other">Created by others</option></select>
      <select id="invPermission" aria-label="My permissions"><option value="">Any permissions</option><option value="copy">Copy</option><option value="modify">Modify</option><option value="transfer">Transfer</option><option value="no-copy">No copy</option><option value="no-modify">No modify</option><option value="no-transfer">No transfer</option></select>
      <button id="invClear">Reset</button>
    </div>
    <div id="invChips" class="ctlBar" hidden></div>
    <div id="invActions" class="invPopup" hidden></div>
    <form id="invEdit" hidden>
      <label for="invEditName" id="invEditLabel"></label>
      <input id="invEditName" type="text" autocomplete="off" maxlength="63" aria-describedby="invEditState" required>
      <small id="invEditState" role="status"></small>
      <div class="ctlBar">
        <span class="ctlFill"></span>
        <button id="invEditCancel" type="button">Cancel</button>
        <button id="invEditSubmit" class="primary" type="submit"></button>
      </div>
    </form>
    <div id="invBody">
      <nav id="invTree" aria-label="Folders"></nav>
      <div id="invGrip" role="separator" aria-label="Folder pane width" aria-orientation="vertical" tabindex="0"></div>
      <div id="invMain">
        <div id="invColumns"><button value="name">Name</button><button value="kind">Type</button><button value="created_at">Acquired</button></div>
        <div id="invList" class="ctlList" role="listbox" aria-label="Inventory contents" aria-multiselectable="true"></div>
      </div>
      <section id="invDetails" hidden></section>
    </div>
    <div class="ctlBar ctlFooter">
      <button id="invCreate" title="New folder" aria-label="New folder" hidden>${art["plus"]}</button>
      <button id="invPin" title="Pin folder to Quick access for this session" aria-label="Pin folder" aria-pressed="false">${art["pin-filled"]}</button>
      <span id="invState" role="status"></span><span class="ctlFill"></span>
      <button id="invRename" title="Rename (F2)" hidden>Rename</button>
      <button id="invOpen" hidden>Open</button>
      <button id="invPrev" title="Previous" aria-label="Previous">${art["chevron-left"]}</button>
      <button id="invNext" title="Next" aria-label="Next">${art["chevron-right"]}</button>
    </div>`;
  const itemIcons = {
    Folder: art["folder-filled"],
    Landmark: art["map-pin-filled"],
    Texture: art["photo-filled"],
    Snapshot: art["camera-filled"],
    Object: art["box"],
    Clothing: art["shirt-filled"],
    Sound: art["volume"],
    Animation: art["walk"],
    Mesh: art["box"],
    Notecard: art["file-text-filled"],
    Script: art["code"],
    Gesture: art["hand-stop"],
    Link: art["link"],
    "Folder link": art["link"],
    Material: art["palette-filled"],
    Environment: art["world"],
    "Body part": art["user-filled"],
    "Calling card": art["user-filled"],
    Item: art["file-filled"],
  };
  const invList = byId("invList"),
    invTree = byId("invTree"),
    invDetails = byId("invDetails"),
    invSearch = byId("invSearch");
  const invState = byId("invState"),
    invViews = byId("invViews"),
    invSorts = byId("invSorts");
  for (const type of Object.keys(itemIcons).sort())
    byId("invType").append(new Option(type, type));
  const openFolders = [null];
  let tabIndex = 0,
    draggingTab = null;
  const folders = [null],
    folderViews = new Map(),
    pinnedFolders = new Map(),
    branches = new Map(),
    expanded = new Set([null]),
    selectedRows = new Set(),
    invActions = byId("invActions");
  const invTabs = byId("invTabs");
  let catalog = "folder",
    recentSort = { order: "created_at", reverse: true };
  const invOrder = () => (catalog === "recent" ? recentSort : prefs);
  invTabs.onclick = (e) => {
    const b = e.target.closest("button");
    if (!b || !status?.desktop || editor?.sending) return;
    catalog = b.value;
    setTree(false);
    revealFolder = null;
    searchHint();
    openInventory(inventoryPath, 0, false);
    if (catalog === "search") {
      invSearch.focus();
      invSearch.select();
    }
  };
  let cursor = 0,
    inventoryPath = null,
    inventoryOffset = 0,
    trail = [],
    anchor,
    revealFolder,
    typePrefix = "",
    lastTyped = 0,
    invPage;
  let prefs,
    invProfile = "";
  // Device-local presentation only. A worker restart invalidates all tokens.
  // Never persist paths, folder handles, search terms, rows or grid IDs.
  const invKey = () => "cypher.inventory.view.1." + invProfile;
  function profileForInventory(fallback) {
    return (
      scope.split("/")[0] ||
      fallback ||
      (typeof current !== "undefined" ? current?.name : "") ||
      ""
    );
  }
  function loadInvPrefs(profile = profileForInventory()) {
    invProfile = profile;
    let saved;
    try {
      saved = JSON.parse(localStorage.getItem(invKey()));
    } catch {}
    prefs = invOptions(saved);
  }
  function invOptions(saved) {
    const allowed = (k, options) =>
      options.includes(saved?.[k]) ? saved[k] : options[0];
    return {
      view: allowed("view", [
        "list",
        "gallery",
        "combination",
        "compact",
        "tiles",
      ]),
      perFolder: saved?.perFolder === true,
      details: saved?.details === true,
      tile: allowed("tile", [128, 96, 192]),
      order: allowed("order", ["name", "kind", "created_at"]),
      reverse: saved?.reverse === true,
      first: saved?.first !== false,
      foldersByName: saved?.foldersByName !== false,
      hoverTips: saved?.hoverTips === true,
      showFavorites: saved?.showFavorites !== false,
      group: allowed("group", ["none", "kind", "created_at"]),
      treeWidth: Number.isInteger(saved?.treeWidth)
        ? Math.min(300, Math.max(140, saved.treeWidth))
        : 192,
    };
  }
  function announceInvPrefs() {
    if (!prefs) return;
    document.dispatchEvent(
      new CustomEvent("cypher-inventory-state", {
        detail: { ...prefs, profile: invProfile, view: currentView() },
      }),
    );
  }
  function saveInvPrefs() {
    try {
      if (invProfile) localStorage.setItem(invKey(), JSON.stringify(prefs));
    } catch {}
    announceInvPrefs();
  }
  document.addEventListener("cypher-inventory-read", ({ detail }) => {
    const profile = profileForInventory(detail?.profile);
    if (!prefs || profile !== invProfile) loadInvPrefs(profile);
    announceInvPrefs();
  });
  function applyInvPrefs(patch) {
    const profile = profileForInventory(patch.profile);
    // A Preferences window opened before switching accounts may still be
    // holding an undo snapshot for the old profile.
    if (patch.profile && profile !== patch.profile) return announceInvPrefs();
    if (!prefs || profile !== invProfile) loadInvPrefs(profile);
    const previous = prefs,
      oldView = currentView();
    prefs = invOptions({ ...prefs, ...patch });
    if (prefs.perFolder && patch.view && scope && visible.has("folders")) {
      folderViews.set(inventoryPath, prefs.view);
      prefs.view = previous.view;
    }
    const requery =
      ["order", "first", "reverse", "group", "foldersByName"].some(
        (k) => previous[k] !== prefs[k],
      ) ||
      (oldView !== currentView() && prefs.group !== "none") ||
      (!prefs.showFavorites && favoritesOnly());
    if (!prefs.showFavorites) invFavorite.setAttribute("aria-pressed", false);
    if (scope && visible.has("folders")) syncInv(requery);
    else saveInvPrefs();
  }
  document.addEventListener("cypher-inventory-apply", ({ detail }) =>
    applyInvPrefs(detail || {}),
  );
  function currentView() {
    return prefs.perFolder
      ? folderViews.get(inventoryPath) || prefs.view
      : prefs.view;
  }
  function invPopup(next) {
    invActions.hidden = next !== invActions;
    if (invActions.hidden) invActions.replaceChildren();
    for (const [btn, menu] of [
      ["invSort", invSorts],
      ["invView", invViews],
    ]) {
      menu.hidden = next !== menu;
      byId(btn).setAttribute("aria-expanded", !menu.hidden);
    }
  }
  document.addEventListener("pointerdown", (e) => {
    if (
      !inventory.contains(e.target) ||
      !e.target.closest(".invPopup,#invSort,#invView")
    )
      invPopup();
    if (
      inventory.classList.contains("invShowTree") &&
      !e.target.closest("#invPane,#invTree,#invActions")
    )
      setTree(false);
  });
  byId("invView").onclick = () => invPopup(invViews.hidden ? invViews : null);
  byId("invSort").onclick = () => invPopup(invSorts.hidden ? invSorts : null);
  function filters(on) {
    byId("invFilters").hidden = !on;
    for (const btn of ["invAdvanced", "invFilter"])
      byId(btn).setAttribute("aria-expanded", on);
    drawChips();
  }
  byId("invAdvanced").onclick = byId("invFilter").onclick = () =>
    filters(byId("invFilters").hidden);
  function resetInventory() {
    closePath();
    openFolders.splice(0, openFolders.length, null);
    tabIndex = 0;
    endTabDrag();
    byId("invStrip").replaceChildren();
    byId("invStrip").hidden = true;
    catalog = "folder";
    recentSort = { order: "created_at", reverse: true };
    invTabs.hidden = true;
    closeEditor();
    clearCut();
    createGrant = null;
    byId("invCreate").hidden = true;
    byId("invRename").hidden = true;
    itemJob++;
    itemWriting = false;
    for (const [key, id] of [
      ["itemNote", "invNote"],
      ["itemScript", "invScript"],
    ]) {
      if (byId("window-" + key)) {
        desktop.close(key, false);
        byId(id).onkeydown = null;
        byId(id).replaceChildren();
      }
    }
    if (byId("window-itemProperties")) {
      desktop.close("itemProperties", false);
      byId("invProperties").replaceChildren();
    }
    folders.splice(1);
    folderViews.clear();
    pinnedFolders.clear();
    branches.clear();
    expanded.clear();
    expanded.add(null);
    selectedRows.clear();
    selectionMode(false);
    anchor = revealFolder = null;
    setTree(false);
    trail = [];
    prefs = invPage = null;
    inventoryPath = null;
    cursor = inventoryOffset = 0;
    invSearch.value = "";
    byId("invType").value = "";
    byId("invAge").value = "";
    byId("invCreator").value = byId("invPermission").value = "";
    byId("invFavorite").setAttribute("aria-pressed", false);
    byId("invOpen").hidden = true;
    byId("invMatch").value = "contains";
    byId("invField").value = "name";
    searchHint();
    invPopup();
    filters(false);
    for (const id of [
      "invPath",
      "invList",
      "invState",
      "invTree",
      "invDetails",
    ])
      byId(id).replaceChildren();
    byId("invParent").onclick =
      byId("invPrev").onclick =
      byId("invNext").onclick =
        null;
  }
  function revealCatalog(mode, { token, name } = {}, source) {
    if (!scope || !status?.desktop || editor) return;
    if (!token && (mode !== "worn" || !name)) return;
    openTool("folders");
    if (!visible.has("folders")) return;
    setTree(false);
    clearInvFilters();
    catalog = mode;
    searchHint();
    if (!token) invSearch.value = String(name).slice(0, 96);
    openInventory(inventoryPath, 0, false, { reveal: token, source });
  }
  document.addEventListener("cypher-inventory-worn", (event) =>
    revealCatalog("worn", event.detail || {}),
  );
  document.addEventListener("cypher-inventory-gesture", (event) =>
    revealCatalog("search", event.detail || {}),
  );
  document.addEventListener("cypher-inventory-native", (event) =>
    revealCatalog("search", event.detail || {}, "native"),
  );
  document.addEventListener("cypher-inventory-landmark", (event) =>
    revealCatalog("search", event.detail || {}, "landmark"),
  );
  function showOriginal(item) {
    if (!item.origin || !invPage?.rows.includes(item)) return;
    clearInvFilters();
    if (/[+"]/.test(item.name)) byId("invMatch").value = "literal";
    browse(item.origin, true, { original: item });
  }
  // ui/inventory/aurora/tabs.rs. The web worker has one set of active
  // grants. Keep navigation, filters and scroll position per tab but no
  // item rows, grants or stale edit selections when switching.
  const filterKeys = [
    "invType",
    "invField",
    "invMatch",
    "invAge",
    "invCreator",
    "invPermission",
  ];
  function tabTitle() {
    if (catalog !== "folder")
      return invTabs.querySelector('[value="' + catalog + '"]').textContent;
    return trail.at(-1)?.name || "My Inventory";
  }
  // Never retain action grants. Resolve each highlight against the
  // new page, ignoring missing or ambiguous matches.
  const highlight = (row) =>
    row?.folder
      ? "folder/" + row.folder
      : row?.locator
        ? "item/" + row.locator
        : null;
  function captureTab() {
    return {
      selection: Array.from(selectedRows, highlight).filter(Boolean),
      anchor: highlight(anchor),
      title: tabTitle(),
      history: [...folders],
      cursor,
      folder: inventoryPath,
      offset: inventoryOffset,
      scroll: invList.scrollTop,
      catalog,
      search: invSearch.value,
      favorite: favoritesOnly(),
      filters: filterKeys.map((key) => byId(key).value),
      advanced: !byId("invFilters").hidden,
    };
  }
  function loadTab(i, move = null) {
    const tab = openFolders[i];
    tabIndex = i;
    openFolders[i] = null;
    folders.splice(0, folders.length, ...tab.history);
    cursor = tab.cursor;
    catalog = tab.catalog;
    revealFolder = null;
    invSearch.value = tab.search;
    filterKeys.forEach((key, j) => {
      byId(key).value = tab.filters[j];
    });
    invFavorite.setAttribute(
      "aria-pressed",
      prefs.showFavorites && tab.favorite,
    );
    filters(tab.advanced);
    searchHint();
    setTree(false);
    openInventory(tab.folder, tab.offset, true, {
      scroll: tab.scroll,
      move,
      selection: move ? null : tab.selection,
      anchor: tab.anchor,
    });
  }
  function canSwitchTab() {
    return (
      !!scope &&
      visible.has("folders") &&
      !editor &&
      !cutting &&
      !invDrag &&
      !itemWriting &&
      !document.hidden
    );
  }
  function switchTab(i, move = null) {
    if (!openFolders[i] || !canSwitchTab()) return;
    openFolders[tabIndex] = captureTab();
    loadTab(i, move);
  }
  // The native plus button duplicates the active tab. Opening a folder
  // with a middle click or its item menu leaves the current page in front.
  function addTab(folder, title, source = tabIndex) {
    if (!canSwitchTab()) return;
    if (openFolders.length >= 20)
      return notice("Close a tab before opening another.");
    if (folder === undefined) {
      const snapshot = openFolders[source] || captureTab();
      openFolders.push({ ...snapshot, selection: [], anchor: null });
      switchTab(openFolders.length - 1);
    } else {
      openFolders.push({
        title,
        history: [folder],
        cursor: 0,
        folder,
        offset: 0,
        scroll: 0,
        catalog: "folder",
        search: "",
        favorite: false,
        advanced: false,
        filters: filterKeys.map((key) => byId(key).options[0].value),
      });
      drawTabs();
      const strip = byId("invStrip");
      strip.scrollLeft = strip.scrollWidth;
    }
  }
  function reorderTab(from, to) {
    if (!canSwitchTab() || from === to || to < 0 || to >= openFolders.length)
      return;
    openFolders.splice(to, 0, ...openFolders.splice(from, 1));
    // Only the active tab is represented by a null slot. Reordering
    // must not refetch or invalidate the active selection.
    tabIndex = openFolders.indexOf(null);
    drawTabs();
    byId("invStrip").children[to]?.firstElementChild.focus({
      preventScroll: true,
    });
  }
  function endTabDrag() {
    draggingTab = null;
    byId("invStrip")
      .querySelectorAll(".invTab")
      .forEach((tab) => tab.classList.remove("before", "after", "moving"));
  }
  function tabActions(e, i) {
    e.preventDefault();
    if (!canSwitchTab()) return;
    invPopup(invActions);
    invActions.replaceChildren();
    const add = (name, run, disabled = false) => {
      const b = button(name, () => {
        invPopup();
        if (canSwitchTab()) run();
      });
      b.disabled = disabled;
      invActions.append(b);
    };
    add("Duplicate tab", () => addTab(undefined, undefined, i));
    const count = openFolders.length;
    if (count > 1) {
      add("Move tab left", () => reorderTab(i, i - 1), i === 0);
      add("Move tab right", () => reorderTab(i, i + 1), i === count - 1);
      add("Close tab", () => closeTab(i));
      add("Close other tabs", () => {
        if (i !== tabIndex) switchTab(i);
        openFolders.splice(0, count, null);
        tabIndex = 0;
        drawTabs();
      });
    }
    positionActions(e);
    invActions.querySelector("button")?.focus();
  }
  function closeTab(i) {
    if (!canSwitchTab() || openFolders.length < 2) return;
    openFolders.splice(i, 1);
    if (i === tabIndex) loadTab(Math.min(i, openFolders.length - 1));
    else {
      if (i < tabIndex) tabIndex--;
      drawTabs();
    }
  }
  function drawTabs() {
    const strip = byId("invStrip");
    strip.replaceChildren();
    strip.hidden = false;
    endTabDrag();
    openFolders.forEach((tab, i) => {
      const title = tab?.title || tabTitle();
      const pair = label("div", "", "invTab");
      const open = button(title, () => switchTab(i));
      pair.oncontextmenu = (e) => tabActions(e, i);
      if (tab?.catalog === "folder")
        dropFolder(open, tab.folder, "folder", tab);
      open.draggable = true;
      open.onmousedown = (e) => {
        if (e.button === 1) e.preventDefault();
      };
      open.ondragstart = (e) => {
        if (!e.dataTransfer || !canSwitchTab() || openFolders.length < 2)
          return e.preventDefault();
        draggingTab = { from: i, scope };
        e.dataTransfer.setData("application/x-cypher-tab", "tab");
        e.dataTransfer.effectAllowed = "move";
        pair.classList.add("moving");
      };
      // A tab drag carries no folder path, grant, resident or item data.
      const at = (e) =>
        i +
        Number(
          e.clientX >=
            pair.getBoundingClientRect().left +
              pair.getBoundingClientRect().width / 2,
        );
      pair.ondragover = (e) => {
        if (!draggingTab || draggingTab.scope !== scope || !canSwitchTab())
          return;
        e.preventDefault();
        e.dataTransfer.dropEffect = "move";
        const before = at(e) === i;
        pair.classList.toggle("before", before);
        pair.classList.toggle("after", !before);
      };
      pair.ondragleave = (e) => {
        if (!pair.contains(e.relatedTarget))
          pair.classList.remove("before", "after");
      };
      pair.ondrop = (e) => {
        if (!draggingTab || draggingTab.scope !== scope || !canSwitchTab())
          return;
        e.preventDefault();
        const from = draggingTab.from,
          gap = at(e);
        endTabDrag();
        reorderTab(from, gap - Number(gap > from));
      };
      open.ondragend = endTabDrag;
      open.title = title;
      open.setAttribute("aria-pressed", i === tabIndex);
      open.onauxclick = (e) => {
        if (e.button === 1) {
          e.preventDefault();
          closeTab(i);
        }
      };
      const close = button("", () => closeTab(i));
      close.innerHTML = art.x;
      close.setAttribute("aria-label", "Close tab " + title);
      close.title = "Close tab";
      close.hidden = openFolders.length < 2;
      pair.append(open, close);
      strip.append(pair);
    });
    const plus = button("", () => addTab());
    plus.id = "invNewTab";
    plus.title = "Duplicate tab";
    plus.setAttribute("aria-label", plus.title);
    plus.innerHTML = art.plus;
    strip.append(plus);
    const active = strip.children[tabIndex];
    const left = active.offsetLeft - active.offsetParent?.clientLeft;
    if (Number.isFinite(left)) {
      if (left < strip.scrollLeft) strip.scrollLeft = left;
      else if (left + active.offsetWidth > strip.scrollLeft + strip.clientWidth)
        strip.scrollLeft = left + active.offsetWidth - strip.clientWidth;
    }
  }
  function browse(folder, remember = true, navigation = null) {
    catalog = "folder";
    searchHint();
    setTree(false);
    invPopup();
    revealFolder = inventoryPath;
    expanded.add(folder);
    if (remember && folders[cursor] !== folder) {
      folders.splice(cursor + 1, folders.length, folder);
      if (folders.length > 100) folders.shift();
      else cursor++;
    }
    invSearch.value = Array.from(navigation?.original?.name || "")
      .slice(0, 60)
      .join("");
    openInventory(folder, 0, true, navigation);
  }
  byId("invBack").onclick = () => {
    if (cursor > 0) browse(folders[--cursor], false);
  };
  byId("invForward").onclick = () => {
    if (cursor + 1 < folders.length) browse(folders[++cursor], false);
  };
  byId("invRoot").onclick = () => browse(null);
  byId("invRefresh").onclick = () =>
    openInventory(inventoryPath, inventoryOffset, true);
  byId("invPin").onclick = () => {
    if (!inventoryPath || !trail.length) return;
    pin(inventoryPath, trail.at(-1).name);
  };
  function pin(folder, name) {
    if (pinnedFolders.has(folder)) pinnedFolders.delete(folder);
    else pinnedFolders.set(folder, name);
    drawTrail();
    drawInvDetails();
  }
  const invFavorite = byId("invFavorite"),
    invGrip = byId("invGrip");
  const favoritesOnly = () =>
    invFavorite.getAttribute("aria-pressed") === "true";
  function drawChips() {
    const chips = byId("invChips");
    chips.replaceChildren();
    for (const id of [
      "invType",
      "invField",
      "invMatch",
      "invAge",
      "invCreator",
      "invPermission",
    ]) {
      const control = byId(id);
      if (!control.selectedIndex) continue;
      const chip = button(control.selectedOptions[0].textContent, () => {
        control.selectedIndex = 0;
        control.onchange();
      });
      chip.title = "Remove filter";
      chip.insertAdjacentHTML("beforeend", art.x);
      chips.append(chip);
    }
    chips.hidden = !chips.childElementCount || !byId("invFilters").hidden;
    byId("invFilter").setAttribute("aria-pressed", !!chips.childElementCount);
  }
  function setTree(open) {
    inventory.classList.toggle("invShowTree", open);
    byId("invPane").setAttribute("aria-expanded", open);
  }
  byId("invPane").onclick = () =>
    setTree(!inventory.classList.contains("invShowTree"));
  function resizeTree(value) {
    prefs.treeWidth = Math.max(140, Math.min(300, Math.round(value)));
    inventory.style.setProperty("--tree-width", prefs.treeWidth + "px");
    invGrip.setAttribute("aria-valuenow", prefs.treeWidth);
  }
  invGrip.setAttribute("aria-valuemin", 140);
  invGrip.setAttribute("aria-valuemax", 300);
  invGrip.onpointerdown = (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    invGrip.setPointerCapture(e.pointerId);
    const start = invTree.getBoundingClientRect().width;
    invGrip.onpointermove = (next) =>
      resizeTree(start + next.clientX - e.clientX);
  };
  invGrip.onlostpointercapture = () => {
    invGrip.onpointermove = null;
    if (prefs) saveInvPrefs();
  };
  invGrip.onkeydown = (e) => {
    if (!["ArrowLeft", "ArrowRight"].includes(e.key) || e.altKey) return;
    e.preventDefault();
    resizeTree(prefs.treeWidth + (e.key === "ArrowLeft" ? -12 : 12));
    saveInvPrefs();
  };
  function invSettings() {
    const view = currentView();
    invList.className = "ctlList " + view;
    resizeTree(prefs.treeWidth);
    inventory.style.setProperty("--inv-tile", prefs.tile + "px");
    byId("invTileSize").value = String(prefs.tile);
    byId("invTileSize").disabled = !["gallery", "combination"].includes(view);
    byId("invGroup").value = prefs.group;
    byId("invGroup").disabled = view !== "list";
    byId("invColumns").hidden = view !== "list";
    byId("invDetail").setAttribute("aria-pressed", prefs.details);
    drawChips();
    byId("invPerFolder").checked = prefs.perFolder;
    const sort = invOrder();
    byId("invReverse").checked = sort.reverse;
    byId("invFirst").checked = prefs.first;
    byId("invHoverTips").checked = prefs.hoverTips;
    byId("invShowFavorites").checked = prefs.showFavorites;
    byId("invFoldersByName").checked = prefs.foldersByName;
    invFavorite.hidden = !prefs.showFavorites;
    for (const b of invViews.querySelectorAll("button")) {
      b.setAttribute("aria-pressed", b.value === view);
      if (b.value === view)
        byId("invView").replaceChildren(b.firstChild.cloneNode(true));
    }
    for (const b of invSorts.querySelectorAll("button"))
      b.setAttribute("aria-pressed", b.value === sort.order);
    for (const b of byId("invColumns").children)
      b.textContent =
        { name: "Name", kind: "Type", created_at: "Acquired" }[b.value] +
        (b.value === sort.order ? (sort.reverse ? " ↓" : " ↑") : "");
  }
  function syncInv(requery = false) {
    saveInvPrefs();
    invSettings();
    if (requery) openInventory(inventoryPath, 0, false);
    else if (invPage) showInventory(invPage);
  }
  invViews.onclick = (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    if (prefs.perFolder) folderViews.set(inventoryPath, b.value);
    else prefs.view = b.value;
    invPopup();
    syncInv(prefs.group !== "none");
  };
  byId("invPerFolder").onchange = (e) => {
    prefs.view = currentView();
    prefs.perFolder = e.target.checked;
    syncInv();
  };
  byId("invTileSize").onchange = (e) => {
    prefs.tile = Number(e.target.value);
    syncInv();
  };
  byId("invGroup").onchange = (e) => {
    prefs.group = e.target.value;
    syncInv(true);
  };
  byId("invDetail").onclick = () => {
    prefs.details = !prefs.details;
    syncInv();
  };
  byId("invColumns").onclick = invSorts.onclick = (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    const sort = invOrder();
    sort.reverse =
      b.value === sort.order ? !sort.reverse : b.value === "created_at";
    sort.order = b.value;
    invPopup();
    syncInv(true);
  };
  byId("invReverse").onchange = (e) => {
    invOrder().reverse = e.target.checked;
    syncInv(true);
  };
  byId("invFirst").onchange = (e) => {
    prefs.first = e.target.checked;
    syncInv(true);
  };
  byId("invFoldersByName").onchange = (e) =>
    applyInvPrefs({ foldersByName: e.target.checked });
  byId("invHoverTips").onchange = (e) =>
    applyInvPrefs({ hoverTips: e.target.checked });
  byId("invShowFavorites").onchange = (e) =>
    applyInvPrefs({ showFavorites: e.target.checked });
  function clearInvFilters() {
    invSearch.value = "";
    byId("invType").value = "";
    byId("invAge").value = "";
    byId("invCreator").value = byId("invPermission").value = "";
    invFavorite.setAttribute("aria-pressed", false);
    byId("invMatch").value = "contains";
    byId("invField").value = "name";
    searchHint();
  }
  byId("invClear").onclick = () => {
    clearInvFilters();
    openInventory(inventoryPath, 0, false);
    invSearch.focus();
  };
  invFavorite.onclick = () => {
    invFavorite.setAttribute("aria-pressed", !favoritesOnly());
    openInventory(inventoryPath, 0, false);
  };
  function searchHint() {
    const field = byId("invField").selectedOptions[0].textContent;
    const source = {
      folder: "this folder",
      search: "all loaded items",
      recent: "recent items",
      worn: "worn items",
    }[catalog];
    const tip = {
      contains:
        "Use + to require all terms, or double quotes for a whole word.",
      pattern: "* matches any number of characters. ? matches one character.",
      number: "Optional text before a trailing number.",
      version: "Optional text before a version such as v2 or 1.2.",
      similar:
        "Ignore a trailing version or number and find names starting with the rest.",
    }[byId("invMatch").value];
    invSearch.title = tip ? "Find (Ctrl+F) · " + tip : "Find (Ctrl+F)";
    invSearch.placeholder = "Search " + source + " by " + field.toLowerCase();
    byId("invAge").options[0].textContent =
      catalog === "recent" ? "Viewer period" : "Any date";
    invFavorite.title =
      catalog === "folder" ? "Favorites in this folder" : "Favorites only";
    invSearch.setAttribute("aria-label", invSearch.placeholder);
  }
  byId("invMatch").onchange = byId("invField").onchange = () => {
    searchHint();
    openInventory(inventoryPath, 0, false);
  };
  byId("invCreator").onchange =
    byId("invPermission").onchange =
    byId("invAge").onchange =
    byId("invType").onchange =
      () => openInventory(inventoryPath, 0, false);
  invSearch.oninput = () => {
    begin("folders").timer = setTimeout(
      () => openInventory(inventoryPath, 0, false),
      220,
    );
  };
  // ui/inventory/shortcuts.rs has its own context. Route an assigned key
  // before row type-ahead or viewer-wide shortcuts. Standalone controllers
  // without Preferences still use the native defaults.
  function defaultInventoryAction(e) {
    const key = e.key.toLowerCase();
    if (e.ctrlKey || e.metaKey) {
      if (e.altKey) return key === "f" ? "filter" : "";
      if (e.shiftKey)
        return { a: "invert-selection", n: "new-folder", tab: "previous-tab" }[
          key
        ];
      return {
        a: "select-all",
        f: "search",
        t: "new-tab",
        w: "close-tab",
        tab: "next-tab",
        " ": "toggle-selection",
      }[key];
    }
    if (e.altKey)
      return {
        arrowleft: "back",
        arrowright: "forward",
        arrowup: "up",
        d: "edit-path",
        enter: "properties",
        p: "preview",
      }[key];
    if (e.shiftKey) return key === "f10" ? "context-menu" : "";
    return { f5: "refresh", backspace: "up", contextmenu: "context-menu" }[key];
  }
  inventory.addEventListener(
    "keydown",
    (e) => {
      if (
        e.defaultPrevented ||
        e.isComposing ||
        editor ||
        !pathBox.hidden ||
        e.target.closest("input,textarea,select,[contenteditable]") ||
        !visible.has("folders") ||
        !scope
      )
        return;
      const action = (window.cypherInventoryAction || defaultInventoryAction)(
        e,
      );
      if (!action) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;
      const buttonKey = {
        back: "invBack",
        forward: "invForward",
        up: "invParent",
        root: "invRoot",
        refresh: "invRefresh",
        preview: "invDetail",
      }[action];
      if (buttonKey) {
        byId(buttonKey).click();
        return;
      }
      if (action === "edit-path") return editPath();
      if (action === "search" || action === "filter") {
        if (action === "filter") filters(true);
        invSearch.focus();
        invSearch.select();
        return;
      }
      if (action === "context-menu" && e.target.closest(".invBranch")) {
        const row = e.target.closest(".invBranch").lastElementChild;
        const r = row.getBoundingClientRect();
        return row.oncontextmenu({
          clientX: r.left,
          clientY: r.bottom,
          target: row,
          preventDefault() {},
        });
      }
      if (action === "context-menu" && e.target.closest(".invTab")) {
        const tab = e.target.closest(".invTab");
        const r = tab.getBoundingClientRect();
        return tabActions(
          { clientX: r.left, clientY: r.bottom, preventDefault() {} },
          [...tab.parentElement.children].indexOf(tab),
        );
      }
      if (action === "new-tab") return addTab();
      if (action === "close-tab") return closeTab(tabIndex);
      if (action === "next-tab" || action === "previous-tab") {
        const next =
          (tabIndex + (action === "next-tab" ? 1 : -1) + openFolders.length) %
          openFolders.length;
        byId("invStrip").children[next]?.firstElementChild.click();
        return;
      }
      if (action.startsWith("view-")) {
        const type = action.slice(5);
        const size = { large: 192, medium: 128, small: 96 }[type];
        const view = size ? "gallery" : type === "details" ? "list" : type;
        if (size) prefs.tile = size;
        invViews.querySelector('button[value="' + view + '"]')?.click();
        return;
      }
      if (!invPage) return;
      if (action === "select-all") return selectPage();
      if (action === "invert-selection") return invertSelection();
      if (action === "new-folder") {
        if (createGrant) startEditor(null);
        return;
      }
      const entries = [...invList.querySelectorAll(".ctlItem")];
      const focused = e.target.closest("#invList .ctlItem");
      const entry = invPage.rows[entries.indexOf(focused)] || picked();
      if (action === "toggle-selection" && entry)
        return choose(entry, { ctrlKey: true });
      if (action === "properties") {
        if (!entry || selectedRows.has(entry)) selectedProperties(entry);
        else showProperties(entry);
        return;
      }
      if (action === "context-menu") {
        if (entry && !selectedRows.has(entry)) choose(entry, {});
        const target =
          focused || entries[invPage.rows.indexOf(picked())] || invList;
        const bounds = target.getBoundingClientRect();
        itemActions(
          {
            target,
            clientX: bounds.left + 24,
            clientY: focused ? bounds.bottom : bounds.top,
            preventDefault() {},
          },
          picked(),
        );
      }
    },
    true,
  );
  inventory.addEventListener("keydown", (e) => {
    if (editor) {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        if (!editor.sending) closeEditor(true);
      }
      return;
    }
    if (!pathBox.hidden) {
      const list = [...pathOptions.querySelectorAll("button")],
        i = list.indexOf(e.target);
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        closePath();
        byId("invPath").querySelector("button:last-child")?.focus();
      } else if (e.key === "Enter" && e.target === pathBox) {
        e.preventDefault();
        pathChoices(true);
      } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        (list[i + (e.key === "ArrowDown" ? 1 : -1)] || pathBox).focus();
      } else if (e.key === "Tab") closePath();
      return;
    }
    if (
      clipboard &&
      !e.target.closest("input,textarea,select,[contenteditable]") &&
      (e.ctrlKey || e.metaKey) &&
      !e.altKey &&
      !e.shiftKey &&
      e.key.toLowerCase() === "v"
    ) {
      e.preventDefault();
      if (!e.repeat) byId("invPaste").click();
      return;
    }
    if (
      e.key === "Escape" &&
      (!invActions.hidden ||
        !invViews.hidden ||
        !invSorts.hidden ||
        inventory.classList.contains("invShowTree"))
    ) {
      invPopup();
      setTree(false);
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (e.defaultPrevented) return;
    if (e.key === "Escape" && !byId("invSelection").hidden) {
      e.preventDefault();
      e.stopPropagation();
      selectionMode(false);
      return;
    }
  });

  // The worker only holds one folder open. Build the tree from its trails
  // and unfiltered pages without fetching other folders behind the user.
  function rememberTree(data, full) {
    function add(parent, child) {
      if (!branches.has(parent)) branches.set(parent, new Map());
      branches.get(parent).set(child.folder, child.name);
      if (pinnedFolders.has(child.folder))
        pinnedFolders.set(child.folder, child.name);
    }
    for (let i = 1; i < trail.length; i++) {
      const parent = i === 1 ? null : trail[i - 1].folder;
      add(parent, trail[i]);
      expanded.add(parent);
    }
    if (full && !data.offset) branches.set(inventoryPath, new Map());
    for (const row of data.rows) if (row.folder) add(inventoryPath, row);
  }
  // Follow the desktop breadcrumb's ~/ path syntax. Only suggest the
  // folder handles already delivered in this session, never guess the
  // first of two same-name entries or trigger a background tree walk.
  const pathBox = byId("invPathEdit"),
    pathOptions = byId("invPathOptions");
  const inventoryPathName = (index = trail.length - 1) =>
    ["~", ...trail.slice(1, index + 1).map((r) => r.name)].join("/");
  function closePath() {
    pathBox.hidden = pathOptions.hidden = true;
    pathBox.value = "";
    pathOptions.replaceChildren();
    byId("invPath").hidden = false;
  }
  function pathChoices(submit = false) {
    const text = pathBox.value.trim();
    const parts = text.split("/").filter(Boolean);
    if (
      parts[0] === "~" ||
      parts[0]?.toLowerCase() ===
        (trail[0]?.name || "My Inventory").toLowerCase()
    )
      parts.shift();
    const last = text.endsWith("/") ? "" : parts.pop() || "";
    let parent = null,
      path = "~";
    pathOptions.replaceChildren();
    pathOptions.hidden = false;
    pathOptions.style.top = pathBox.offsetTop + pathBox.offsetHeight + 2 + "px";
    const warn = (message) => pathOptions.append(label("small", message));
    for (const part of parts) {
      const matches = [...(branches.get(parent) || [])].filter(
        ([, name]) => name.toLowerCase() === part.toLowerCase(),
      );
      if (matches.length !== 1)
        return warn(
          matches.length
            ? "Several folders match. Open their parent to choose."
            : "Open this folder in the tree first.",
        );
      parent = matches[0][0];
      path += "/" + matches[0][1];
    }
    const needle = last.toLowerCase();
    const matches = [...(branches.get(parent) || [])].filter(([, name]) =>
      name.toLowerCase().startsWith(needle),
    );
    const exact = matches.filter(([, name]) => name.toLowerCase() === needle);
    if (submit) {
      if (!last) return browse(parent);
      if (exact.length === 1) return browse(exact[0][0]);
      if (matches.length === 1) return browse(matches[0][0]);
    }
    if (exact.length > 1) warn("Several matching folders. Choose one below.");
    else if (!matches.length) warn("No matching folders in the loaded tree.");
    matches.sort(([, a], [, b]) =>
      a.localeCompare(b, undefined, { numeric: true }),
    );
    for (const [id, name] of matches.slice(0, 10))
      pathOptions.append(button(path + "/" + name, () => browse(id)));
    if (matches.length > 10) warn("Type more to narrow the list.");
  }
  function editPath(path = inventoryPathName()) {
    if (editor || !invPage || catalog !== "folder") return;
    setTree(false);
    byId("invPath").hidden = true;
    pathBox.hidden = false;
    pathBox.value = path;
    pathBox.focus();
    pathBox.select();
    pathChoices();
  }
  pathBox.oninput = () => pathChoices();
  byId("invPath").onclick = (e) => {
    if (e.target === byId("invPath")) editPath();
  };
  document.addEventListener("pointerdown", (e) => {
    if (!pathBox.hidden && !e.target.closest("#invPathEdit,#invPathOptions"))
      closePath();
  });
  function drawTrail() {
    drawTabs();
    const path = byId("invPath");
    path.replaceChildren(
      ...trail.map((p, i) => {
        const folder = i === 0 ? null : p.folder;
        const b = dropFolder(
          button(p.name, () => browse(folder)),
          folder,
        );
        b.oncontextmenu = (e) =>
          itemActions(e, {
            name: p.name,
            kind: "Folder",
            folder,
            path: inventoryPathName(i),
          });
        b.onauxclick = (e) => {
          if (e.button === 1) {
            e.preventDefault();
            addTab(folder, p.name);
          }
        };
        return b;
      }),
    );
    if (catalog !== "folder") {
      const title = button("My Inventory", () => browse(inventoryPath, false));
      title.title = "Return to the current folder";
      path.append(title);
    }
    path.scrollLeft = path.scrollWidth;
    const pinned = pinnedFolders.has(inventoryPath);
    byId("invPin").disabled = !inventoryPath || !trail.length;
    byId("invPin").setAttribute("aria-pressed", pinned);
    byId("invPin").title = pinned
      ? "Remove from Quick access"
      : "Pin folder to Quick access for this session";
    const scroll = invTree.scrollTop;
    const tree = document.createDocumentFragment();
    function entry(name, token, depth, quick = false) {
      const row = label("div", "", "invBranch");
      row.style.paddingLeft = Math.min(depth, 6) * 12 + "px";
      row.dataset.depth = String(depth);
      const arrow = button("", () => {
        if (expanded.has(token)) expanded.delete(token);
        else expanded.add(token);
        drawTrail();
      });
      arrow.className = "invArrow";
      arrow.innerHTML = art["chevron-right"];
      arrow.setAttribute("aria-expanded", expanded.has(token));
      arrow.setAttribute(
        "aria-label",
        (expanded.has(token) ? "Collapse " : "Expand ") + name,
      );
      arrow.disabled = quick || !branches.get(token)?.size;
      const b = dropFolder(
        button("", () => browse(token)),
        token,
      );
      b.innerHTML = quick
        ? art["pin-filled"]
        : token
          ? art["folder-filled"]
          : art["briefcase-filled"];
      b.append(label("span", name));
      b.title = name;
      if (!arrow.disabled) b.setAttribute("aria-expanded", expanded.has(token));
      b.onauxclick = (e) => {
        if (e.button === 1) {
          e.preventDefault();
          addTab(token, name);
        }
      };
      if (token === inventoryPath) b.setAttribute("aria-current", "page");
      b.oncontextmenu = (e) =>
        itemActions(e, { name, kind: "Folder", folder: token });
      row.append(arrow, b);
      tree.append(row);
    }
    if (pinnedFolders.size) {
      tree.append(label("h3", "Quick access"));
      for (const [token, name] of pinnedFolders) entry(name, token, 0, true);
    }
    tree.append(label("h3", "Folders"));
    const seen = new Set();
    function visit(token, name, depth) {
      if (depth >= 48 || seen.has(token)) return;
      seen.add(token);
      entry(name, token, depth);
      if (expanded.has(token))
        for (const [key, child] of branches.get(token) || [])
          visit(key, child, depth + 1);
    }
    visit(null, trail[0]?.name || "My Inventory", 0);
    invTree.replaceChildren(tree);
    invTree.scrollTop = scroll;
  }
  // Navigate loaded branches without fetching unrelated folders.
  invTree.onkeydown = (e) => {
    if (
      e.defaultPrevented ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey ||
      e.isComposing
    )
      return;
    const branch = e.target.closest(".invBranch");
    if (!branch) return;
    const all = [...invTree.querySelectorAll(".invBranch")];
    const at = all.indexOf(branch);
    const arrow = branch.firstElementChild;
    const expanded = arrow.getAttribute("aria-expanded") === "true";
    let next = at;
    switch (e.key) {
      case "ArrowDown":
        next++;
        break;
      case "ArrowUp":
        next--;
        break;
      case "Home":
        next = 0;
        break;
      case "End":
        next = all.length - 1;
        break;
      case "ArrowRight":
        if (!arrow.disabled) {
          if (expanded) next++;
          else arrow.click();
        }
        break;
      case "ArrowLeft":
        if (!arrow.disabled && expanded) arrow.click();
        else if (Number(branch.dataset.depth) > 0) {
          while (
            next > 0 &&
            Number(all[next].dataset.depth) >= Number(branch.dataset.depth)
          )
            next--;
        }
        break;
      default:
        return;
    }
    e.preventDefault();
    e.stopPropagation();
    const branches = invTree.querySelectorAll(".invBranch");
    branches[
      Math.max(0, Math.min(branches.length - 1, next))
    ]?.lastElementChild?.focus();
  };
  const invDate = new Intl.DateTimeFormat(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
  const dated = (row) =>
    Number.isFinite(row.created_at) &&
    row.created_at > 0 &&
    row.created_at <= 8640000000000;
  const acquired = (row) =>
    dated(row) ? invDate.format(row.created_at * 1000) : "";
  function since(days) {
    const now = new Date();
    now.setHours(0, 0, 0, 0);
    return now.setDate(now.getDate() - days + 1) / 1000;
  }
  function dateGroup(item) {
    if (item.folder) return "Folders";
    if (!dated(item)) return "No date";
    for (const [days, name] of [
      [1, "Today"],
      [2, "Yesterday"],
      [7, "In the last 7 days"],
      [30, "In the last 30 days"],
    ])
      if (item.created_at >= since(days)) return name;
    return new Date(item.created_at * 1000).getFullYear() ===
      new Date().getFullYear()
      ? "Earlier this year"
      : "A long time ago";
  }
  const picked = () =>
    selectedRows.size === 1 ? selectedRows.values().next().value : null;
  function drawInvDetails() {
    const count = selectedRows.size;
    const one = picked();
    byId("invCompare").disabled = !propertyRows().length;
    byId("invAll").disabled = byId("invInvert").disabled =
      !invPage?.rows.length;
    byId("invNone").disabled = !count;
    byId("invOpen").hidden = !one?.folder && !one?.origin;
    byId("invOpen").textContent = one?.origin ? "Show folder" : "Open";
    byId("invRename").hidden = !one?.rename;
    byId("invCreate").hidden = !createGrant || !invPage;
    renderClipboard();
    if (invPage) {
      const { offset, rows, count: total } = invPage;
      invState.textContent =
        (total
          ? offset + 1 + "–" + (offset + rows.length) + " of " + total
          : "0 entries") + (count ? " · " + count + " selected" : "");
    }
    invDetails.hidden = !prefs.details;
    invDetails.replaceChildren();
    if (!prefs.details || (!trail.length && !one && !count)) return;
    const item = one || { kind: "Folder", name: trail.at(-1)?.name };
    const glyph = label("span", "", "ctlTree");
    glyph.innerHTML =
      count > 1
        ? art["stack-2-filled"]
        : itemIcons[item.kind] || itemIcons.Item;
    const block = label("div", "", "invFacts");
    if (count > 1) {
      const kinds = new Map();
      for (const row of selectedRows)
        kinds.set(row.kind, (kinds.get(row.kind) || 0) + 1);
      block.append(
        label("h3", count + " selected"),
        label("small", [...kinds].map(([k, n]) => k + " × " + n).join(" · ")),
      );
    } else {
      block.append(
        label("h3", item.name),
        label(
          "small",
          item.kind + (item.favorite === true ? " · Favorite" : ""),
        ),
      );
      if (dated(item))
        block.append(
          label(
            "p",
            "Acquired " + new Date(item.created_at * 1000).toLocaleString(),
          ),
        );
    }
    block.append(
      label("p", item.location || trail.map((p) => p.name).join(" › ")),
    );
    if (one?.origin)
      block.append(button("Show original folder", () => showOriginal(one)));
    if (one?.folder)
      block.append(
        button(
          pinnedFolders.has(one.folder) ? "Unpin" : "Pin to Quick access",
          () => pin(one.folder, one.name),
        ),
      );
    if (canUseItem(one))
      block.append(button("Actions", (e) => itemActions(e, one)));
    if (count > 1 && propertyRows().length)
      block.append(button("Properties", () => selectedProperties()));
    if (count > 1 && [...selectedRows].every((item) => item.folder))
      block.append(button(pinSelectionTitle(), pinSelection));
    if (one?.properties)
      block.append(button("Properties", () => showProperties(one)));
    if (one?.relocate) {
      if (one.restore != null)
        block.append(button("Restore", () => confirmMove("restore", one)));
      else {
        block.append(button("Cut", () => cutEntry(one)));
        if (one.trash)
          block.append(
            button("Move to Trash", () => confirmMove("trash", one)),
          );
      }
    }
    invDetails.append(glyph, block);
  }
  // Cypher ui/inventory/properties.rs, read-only. The worker exposes
  // declared flags, not the agent's effective rights. Never use these
  // flags to grant actions, previews or access to asset identifiers.
  function propertyRows() {
    return (
      invPage?.rows.filter(
        (row) => selectedRows.has(row) && row.properties && !row.folder,
      ) || []
    );
  }
  function selectedProperties(start) {
    const rows = propertyRows();
    if (rows.length)
      showProperties(rows.includes(start) ? start : rows[0], rows);
  }
  function showProperties(item, rows = [item]) {
    const data = item?.properties;
    if (!data || item.folder) return;
    let sheet = byId("invProperties");
    if (!sheet) {
      sheet = label("section", "");
      sheet.id = "invProperties";
      inventory.append(sheet);
      desktop.add(
        "itemProperties",
        "Object Properties",
        ["invProperties"],
        [350, 610, 288, 230, "center", undefined, false, "briefcase-filled"],
      );
    }
    const header = label("div", "", "invHeadline");
    const glyph = label("span", "");
    glyph.innerHTML = itemIcons[item.kind] || itemIcons.Item;
    const heading = label("div", "");
    heading.append(label("h3", item.name), label("span", item.kind));
    header.append(glyph, heading);
    const facts = label("dl", "");
    const add = (name, value) =>
      facts.append(label("dt", name), label("dd", value));
    const person = (self) =>
      self == null ? "Unknown" : self ? "You" : "Another resident";
    if (item.location) add("Location", item.location);
    if (item.worn) add("Status", "Worn");
    if (data.held) {
      const held = ["Modify", "Copy", "Transfer"].filter(
        (k) => data.held[k.toLowerCase()] === true,
      );
      add("You can", held.join(" · ") || "None of the listed actions");
    }
    add("Creator", person(data.created_by_you));
    add("Owner", data.group_owned ? "Group" : person(data.owned_by_you));
    add(
      "Acquired",
      dated(item)
        ? new Date(item.created_at * 1000).toLocaleString()
        : "Unknown",
    );
    const sale = ["", "Original", "Copy", "Contents"][data.sale_type];
    add("For sale", sale ? sale + " · L$" + data.sale_price : "No");
    const rights = label("table", "");
    rights.createCaption().textContent = "Permissions";
    const columns = ["Modify", "Copy", "Transfer"];
    const title = rights.createTHead().insertRow();
    for (const value of ["", ...columns]) title.append(label("th", value));
    const body = rights.createTBody();
    const permissions = [columns.join(" / ")];
    for (const [key, name] of [
      ["owner", "Owner"],
      ["group", "Group"],
      ["everyone", "Everyone"],
      ["next_owner", "Next owner"],
    ]) {
      const row = body.insertRow();
      row.append(label("th", name));
      permissions.push(
        name +
          "    " +
          columns
            .map((column) =>
              data.permissions?.[key]?.[column.toLowerCase()] === true
                ? "Yes"
                : "No",
            )
            .join(" / "),
      );
      for (const column of columns) {
        const check = document.createElement("input");
        check.type = "checkbox";
        check.checked =
          data.permissions?.[key]?.[column.toLowerCase()] === true;
        check.disabled = true;
        check.setAttribute("aria-label", name + " " + column.toLowerCase());
        row.insertCell().append(check);
      }
    }
    sheet.replaceChildren(
      header,
      label("h4", "Description"),
      label("p", data.description || "—"),
      facts,
      rights,
      label("small", "Read-only item permissions. Your own access may differ."),
    );
    sheet.scrollTop = 0;
    if (rows.length > 1) {
      // Keep only the redacted snapshot for comparison. No stale inventory
      // operation is offered by this independent read-only window.
      const navigation = label("div", "", "invCompareBar");
      const choice = label("select", "");
      choice.setAttribute("aria-label", "Selected item");
      rows.forEach((r, i) =>
        choice.append(
          new Option(i + 1 + " / " + rows.length + " · " + r.name, String(i)),
        ),
      );
      const at = rows.indexOf(item);
      choice.value = String(at);
      const move = (index, focus) => {
        showProperties(rows[index], rows);
        sheet.querySelector(focus)?.focus();
      };
      choice.onchange = () => move(choice.selectedIndex, "select");
      const arrow = (n) => {
        const title = n < 0 ? "Previous item" : "Next item";
        const b = button("", () =>
          move(
            (at + n + rows.length) % rows.length,
            '[aria-label="' + title + '"]',
          ),
        );
        b.title = title;
        b.setAttribute("aria-label", title);
        b.innerHTML = art[n < 0 ? "chevron-left" : "chevron-right"];
        return b;
      };
      navigation.append(arrow(-1), choice, arrow(1));
      sheet.prepend(navigation);
    }
    if (data.permissions)
      sheet.append(
        button("Copy permissions", async () => {
          try {
            await navigator.clipboard.writeText(permissions.join("\n"));
            notice("Permission summary copied.");
          } catch {
            notice("Could not copy the permission summary.");
          }
        }),
      );
    desktop.open("itemProperties");
  }
  function showDetails() {
    if (!prefs.details) {
      prefs.details = true;
      saveInvPrefs();
      byId("invDetail").setAttribute("aria-pressed", "true");
    }
    drawInvDetails();
  }
  // ui/inventory/shortcuts.rs: F2 edits a single entry. A token is
  // scoped to one worker snapshot, distinct from a folder's navigation
  // handle. Only the first submit writes. Polls only read the receipt.
  const editForm = byId("invEdit"),
    editName = byId("invEditName"),
    editState = byId("invEditState");
  let createGrant, editor, clipboard, cutting;
  const clipboardBar = byId("invClipboard");
  function renderClipboard() {
    clipboardBar.hidden = !clipboard;
    clipboardBar.firstElementChild.textContent = clipboard
      ? "Cut · " + clipboard.name
      : "";
    byId("invPaste").disabled =
      !clipboard ||
      !invPage ||
      !createGrant ||
      clipboard.from === inventoryPath ||
      (clipboard.folder && trail.some((p) => p.folder === clipboard.folder));
  }
  function clearCut() {
    cutting = null;
    clearTimeout(clipboard?.timer);
    clipboard = null;
    renderClipboard();
  }
  async function cutEntry(item) {
    if (
      !item?.relocate ||
      item.restore != null ||
      editor ||
      !invPage ||
      !scope ||
      cutting
    )
      return;
    const job = { key: scope, from: inventoryPath };
    cutting = job;
    try {
      const result = await command("inventory", {
        folder: job.from,
        changes: { action: "cut", token: item.relocate },
      });
      if (cutting !== job || scope !== job.key) return;
      clearCut();
      if (typeof result.clipboard !== "string" || !result.clipboard) {
        notice("Unable to cut this entry. Refresh the folder.");
        return;
      }
      // Keep only the single-use worker receipt and display text in memory.
      clipboard = {
        token: result.clipboard,
        name: item.name,
        folder: item.folder,
        from: job.from,
        timer: setTimeout(clearCut, 600000),
      };
      renderClipboard();
      return clipboard;
    } catch (e) {
      if (cutting === job && scope === job.key) {
        clearCut();
        notice(e.message);
      }
    }
  }
  // Keep native drag payloads private to this document. A drop requests
  // the same Cut receipt and current destination page as the menu. Only
  // the subsequent explicit Move confirmation can issue a grid write.
  let invDrag = null;
  function endInvDrag() {
    inventory
      .querySelectorAll(".invDrop,.invDragging")
      .forEach((node) => node.classList.remove("invDrop", "invDragging"));
    invDrag = null;
    endTabDrag();
  }
  function dragEntry(node, item) {
    if (!item.relocate || item.restore != null) return;
    node.draggable = true;
    node.ondragstart = (e) => {
      if (
        !e.dataTransfer ||
        !invPage?.rows.includes(item) ||
        !scope ||
        editor ||
        cutting ||
        clipboard ||
        !byId("invSelection").hidden ||
        (selectedRows.has(item) && selectedRows.size > 1)
      ) {
        e.preventDefault();
        return;
      }
      choose(item, {});
      invDrag = { item, page: invPage, key: scope };
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("application/x-cypher-entry", "move");
      node.classList.add("invDragging");
    };
    node.ondragend = endInvDrag;
  }
  function dropFolder(node, folder, destination = "folder", tab = null) {
    const allowed = () =>
      invDrag &&
      invDrag.key === scope &&
      invDrag.page === invPage &&
      visible.has("folders") &&
      !editor &&
      !cutting &&
      !clipboard &&
      inventoryPath !== folder &&
      (!invDrag.item.folder || folder !== invDrag.item.folder) &&
      (destination === "folder" ||
        (destination === "trash" && invDrag.item.trash));
    node.ondragover = (e) => {
      if (!allowed()) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      node.classList.add("invDrop");
    };
    node.ondragleave = (e) => {
      if (!node.contains(e.relatedTarget)) node.classList.remove("invDrop");
    };
    node.ondrop = async (e) => {
      if (!allowed()) return;
      e.preventDefault();
      const { item, page, key } = invDrag;
      endInvDrag();
      if (destination === "trash") {
        confirmMove("trash", item);
        return;
      }
      const move = await cutEntry(item);
      if (
        move &&
        clipboard === move &&
        scope === key &&
        invPage === page &&
        visible.has("folders") &&
        !editor
      ) {
        if (tab) switchTab(openFolders.indexOf(tab), move);
        else browse(folder, true, { move });
      }
    };
    return node;
  }
  dropFolder(byId("invRoot"), null);
  byId("invCancelCut").onclick = clearCut;
  byId("invPaste").onclick = () => confirmMove("paste", null);
  function confirmMove(action, item) {
    if (!scope || !invPage || editor || cutting) return;
    const paste = action === "paste",
      trash = action === "trash";
    const entry = paste ? clipboard : item;
    if (!entry || (paste ? byId("invPaste").disabled : !item.relocate)) return;
    const token = paste ? clipboard.token : item.relocate;
    const destination = trash
      ? "Trash"
      : paste
        ? trail.at(-1)?.name || "My Inventory"
        : item.restore;
    const focus = paste
      ? byId("invPaste")
      : invList.querySelectorAll(".ctlItem")[invPage.rows.indexOf(item)];
    editor = {
      key: scope,
      folder: inventoryPath,
      token,
      action,
      focus,
      item,
      entryName: entry.name,
      destination,
    };
    invPopup();
    editName.hidden = editName.disabled = true;
    const operation = action === "restore" ? "Restore" : "Move";
    byId("invEditLabel").textContent =
      operation + " “" + entry.name + "” to “" + destination + "”?";
    byId("invEditSubmit").textContent = trash ? "Move to Trash" : operation;
    byId("invEditSubmit").disabled = byId("invEditCancel").disabled = false;
    editState.textContent = entry.folder
      ? "Only empty, unlocked folders can be moved."
      : "";
    setEditor(true);
    byId("invEditCancel").focus();
  }
  function setEditor(open) {
    editForm.hidden = !open;
    for (const child of inventory.children)
      if (child !== editForm) child.inert = open;
  }
  function closeEditor(restore = false) {
    if (!editor) return;
    const { timer, focus } = editor;
    clearTimeout(timer);
    editor = null;
    editForm.reset();
    editName.hidden = false;
    editState.textContent = "";
    byId("invEditLabel").textContent = "";
    setEditor(false);
    if (restore && focus?.isConnected) focus.focus();
  }
  function startEditor(item) {
    const token = item ? item.rename : createGrant;
    if (!token || !scope || !invPage || editor) return;
    const focus = item
      ? invList.querySelectorAll(".ctlItem")[invPage.rows.indexOf(item)]
      : byId("invCreate");
    editor = { key: scope, folder: inventoryPath, token, item, focus };
    invPopup();
    editName.disabled = byId("invEditCancel").disabled = false;
    byId("invEditLabel").textContent = item
      ? "Rename " + item.name
      : "New folder in " + (trail.at(-1)?.name || "My Inventory");
    byId("invEditSubmit").textContent = item ? "Rename" : "Create";
    editName.value = item?.name || "New Folder";
    validateEdit();
    setEditor(true);
    editName.focus();
    editName.select();
  }
  function validateEdit() {
    const name = editName.value.trim();
    const valid =
      name.length > 0 &&
      name.length <= 63 &&
      !/[^ -~]|[|]/.test(editName.value);
    byId("invEditSubmit").disabled = !valid || name === editor?.item?.name;
    editState.textContent = valid
      ? ""
      : "Use 1–63 printable ASCII characters, excluding |.";
  }
  editName.oninput = validateEdit;
  byId("invEditCancel").onclick = () => closeEditor(true);
  byId("invCreate").onclick = () => startEditor(null);
  byId("invRename").onclick = () => {
    if (picked()) startEditor(picked());
  };
  editForm.onsubmit = (e) => {
    e.preventDefault();
    if (
      !editor ||
      editor.sending ||
      editor.key !== scope ||
      !visible.has("folders") ||
      document.hidden
    )
      return;
    if (!editor.action) validateEdit();
    if (byId("invEditSubmit").disabled) return;
    const job = editor;
    job.sending = true;
    if (job.action === "paste") {
      job.source = clipboard?.from;
      job.movedFolder = clipboard?.folder;
      job.destinationGrant = createGrant;
    }
    editName.disabled =
      byId("invEditCancel").disabled =
      byId("invEditSubmit").disabled =
        true;
    editState.textContent = "Waiting for inventory confirmation…";
    const name = editName.value.trim(),
      deadline = Date.now() + 55000;
    const unconfirmed =
      "Inventory change not confirmed. Refresh before trying again.";
    function finish(message, confirmed = false) {
      if (editor !== job || job.key !== scope) return;
      closeEditor();
      if (job.action) {
        clearCut();
        if (confirmed && job.item?.folder) {
          branches.get(job.folder)?.delete(job.item.folder);
          if (job.action === "trash") pinnedFolders.delete(job.item.folder);
        }
      }
      if (
        confirmed &&
        !job.action &&
        job.item?.folder &&
        pinnedFolders.has(job.item.folder)
      )
        pinnedFolders.set(job.item.folder, name);
      if (confirmed && job.item?.properties && byId("window-itemProperties")) {
        desktop.close("itemProperties", false);
        byId("invProperties").replaceChildren();
      }
      notice(message);
      // Never optimistically rename a row. Reload even when the response
      // was lost: the grid may already have accepted this one-shot write.
      openInventory(job.folder, 0, true);
    }
    async function submit(changes) {
      if (editor !== job || job.key !== scope) return;
      if (Date.now() > deadline) return finish(unconfirmed);
      try {
        const reply = await command("inventory", {
          folder: job.folder,
          changes,
        });
        if (editor !== job || job.key !== scope) return;
        if (
          reply.pending === true &&
          typeof reply.ticket === "string" &&
          reply.ticket
        ) {
          job.timer = setTimeout(
            () => submit({ action: "status", token: reply.ticket }),
            450,
          );
          return;
        }
        if (reply.confirmed !== true) return finish(unconfirmed);
        if (job.action) {
          if (job.movedFolder)
            branches.get(job.source)?.delete(job.movedFolder);
          finish(
            (job.action === "restore" ? "Restored " : "Moved ") +
              job.entryName +
              " to " +
              job.destination,
            true,
          );
        } else
          finish(
            job.item ? "Renamed to " + name : "Created folder " + name,
            true,
          );
      } catch (e) {
        finish(e.message && e.name === "Error" ? e.message : unconfirmed);
      }
    }
    if (job.action) {
      submit({
        action: job.action,
        token: job.token,
        destination: job.destinationGrant,
      });
      return;
    }
    submit({
      action: job.item ? "rename" : "new_folder",
      token: job.token,
      name,
    });
  };
  // Viewer-only item actions use a fresh native preflight. Declared
  // permission masks in the properties table never enable a command.
  const viewerLabels = {
    wear: "Wear",
    add: "Add",
    take_off: "Take off",
    attach: "Attach",
    detach: "Detach",
    play_animation: "Play in world",
    play_local: "Play locally",
    stop_animation: "Stop animation",
    activate: "Activate",
    deactivate: "Deactivate",
    play_gesture: "Play gesture",
    stop_gesture: "Stop gesture",
    map: "Show on Map",
    teleport: "Teleport",
    read: "Open notecard",
  };
  let itemJob = 0,
    itemWriting = false;
  function canUseItem(item) {
    return !!(
      status?.desktop &&
      item?.viewer &&
      scope &&
      visible.has("folders") &&
      invPage?.rows.includes(item)
    );
  }
  function viewerInspect(item) {
    return command("items", { action: "inspect", target: item.viewer });
  }
  // Shared Inventory and Build Contents reader. Use a plain text value
  // throughout. A privileged script editor, embedded inventory, executable
  // markup, external links and exports have no role in this viewer.
  function previewDocument(item, reply) {
    const script = item.kind === "Script";
    const key = script ? "itemScript" : "itemNote",
      id = script ? "invScript" : "invNote";
    let sheet = byId(id);
    if (!sheet) {
      sheet = label("section", "", "invDocument");
      sheet.id = id;
      inventory.append(sheet);
      if (script && !byId("floater-code")) {
        const codeIcon = document.createElement("template");
        codeIcon.id = "floater-code";
        codeIcon.innerHTML = art.code;
        document.body.append(codeIcon);
      }
      desktop.add(
        key,
        script ? "Script" : "Notecard",
        [id],
        [
          script ? 680 : 480,
          500,
          285,
          210,
          "center",
          undefined,
          false,
          script ? "code" : "message-filled",
        ],
      );
      const frame = byId("window-" + key);
      new MutationObserver(() => {
        if (frame.hidden) {
          sheet.onkeydown = null;
          sheet.replaceChildren();
        }
      }).observe(frame, { attributes: true, attributeFilter: ["hidden"] });
    }
    const text = label("textarea", "");
    text.readOnly = true;
    text.setAttribute("aria-label", script ? "Script source" : "Notecard text");
    text.value = reply.text;
    text.wrap = script ? "off" : "soft";
    const find = label("input", "");
    find.type = "search";
    find.placeholder = "Find";
    find.setAttribute("aria-label", "Find text");
    for (const field of [text, find]) {
      field.spellcheck = false;
      field.autocomplete = "off";
      field.autocapitalize = "off";
      field.translate = false;
    }
    for (const name of ["copy", "cut", "dragstart", "contextmenu"])
      text.addEventListener(name, (e) => e.preventDefault());
    const bar = label("div", "", "ctlBar invFind");
    const count = label("small", "");
    count.setAttribute("role", "status");
    const wrap = label("input", "");
    wrap.type = "checkbox";
    wrap.checked = !script;
    const word = label("label", "");
    word.append(wrap, "Wrap");
    wrap.onchange = () => {
      text.wrap = wrap.checked ? "soft" : "off";
      text.style.whiteSpace = wrap.checked ? "pre-wrap" : "pre";
    };
    wrap.onchange();
    let matches = [],
      current = -1;
    function move(delta, focus) {
      if (!matches.length) return;
      current = (current + delta + matches.length) % matches.length;
      const [start, end] = matches[current];
      text.focus({ preventScroll: true });
      text.setSelectionRange(start, end);
      // Browsers scroll a focused selection into view on updates. Where
      // that is delayed, position the matching line in a long script.
      if (!wrap.checked) {
        const line = text.value.slice(0, start).split("\n").length - 1;
        text.scrollTop = Math.max(
          0,
          line * parseFloat(getComputedStyle(text).lineHeight) -
            text.clientHeight / 2,
        );
      }
      if (focus) find.focus({ preventScroll: true });
      count.textContent = current + 1 + " / " + matches.length;
    }
    const previous = button("", () => move(-1, false)),
      next = button("", () => move(1, false));
    previous.setAttribute("aria-label", "Previous match");
    next.setAttribute("aria-label", "Next match");
    previous.innerHTML = art["chevron-left"];
    next.innerHTML = art["chevron-right"];
    previous.disabled = next.disabled = true;
    find.oninput = () => {
      matches = [];
      current = -1;
      if (find.value) {
        const escaped = Array.from(find.value)
          .map((c) => ("^$.*+?()[]{}|\\".includes(c) ? "\\" + c : c))
          .join("");
        for (const hit of text.value.matchAll(new RegExp(escaped, "giu")))
          matches.push([hit.index, hit.index + hit[0].length]);
      }
      previous.disabled = next.disabled = !matches.length;
      count.textContent = find.value ? "0 / 0" : "";
      if (matches.length) move(1, true);
      else text.setSelectionRange(0, 0);
    };
    find.onkeydown = (e) => {
      if (e.key === "Enter" && !e.isComposing) {
        e.preventDefault();
        move(e.shiftKey ? -1 : 1, true);
      }
      if (e.key === "Escape") {
        e.stopPropagation();
        e.preventDefault();
        find.value = "";
        find.oninput();
        text.focus();
      }
    };
    sheet.onkeydown = (e) => {
      if (!(e.ctrlKey || e.metaKey) || e.isComposing) return;
      if (e.key.toLowerCase() === "f") {
        e.preventDefault();
        find.focus();
        find.select();
      }
      if (["s", "p"].includes(e.key.toLowerCase())) e.preventDefault();
    };
    bar.append(find, count, previous, next, word);
    sheet.replaceChildren(
      label("strong", item.name),
      bar,
      text,
      label(
        "small",
        reply.truncated
          ? "Preview truncated. Open the desktop viewer to read the rest."
          : "Read only",
      ),
    );
    desktop.open(key);
    text.focus({ preventScroll: true });
  }
  window.cypherContentPreview = (key, item, reply) => {
    if (
      key === scope &&
      scope &&
      visible.has("build") &&
      status?.desktop &&
      [7, 10].includes(item.type) &&
      typeof reply.text === "string"
    )
      previewDocument(
        { kind: item.type === 10 ? "Script" : "Notecard", name: item.name },
        reply,
      );
  };
  async function viewerAction(item, action, approval, point) {
    if (
      !canUseItem(item) ||
      itemWriting ||
      !Object.hasOwn(viewerLabels, action)
    )
      return;
    const read = action === "map" || action === "read";
    const args = { target: item.viewer, action };
    if (!read) {
      if (!approval) return;
      const warning =
        {
          wear: " This may replace an existing layer or body part.",
          attach: " Attached objects can run scripts.",
          play_gesture:
            " A gesture can send chat, play sounds and animate your avatar.",
          activate: " A gesture can send chat when triggered.",
        }[action] || "";
      const ask =
        action === "teleport"
          ? (window.cypherConfirmTeleport ?? window.confirm)
          : window.confirm;
      if (
        !ask(
          viewerLabels[action] +
            " — " +
            item.name +
            (point ? " to " + point.name : "") +
            "?" +
            warning,
        ) ||
        !canUseItem(item)
      )
        return;
      args.enabled = true;
      args.input = { approval };
      if (point) args.input.point = point.id;
      itemWriting = true;
    }
    const run = ++itemJob,
      key = scope;
    const valid = () => run === itemJob && scope === key;
    try {
      let result = await command("items", args);
      if (!valid()) return;
      const poll = read
        ? result.ticket
          ? { ...args, input: { ticket: result.ticket } }
          : args
        : {
            target: item.viewer,
            action: "status",
            input: { ticket: result.ticket },
          };
      if (result.pending && !read && !result.ticket)
        throw Error("No receipt. Check the viewer before trying again.");
      for (let i = 0; result.pending && i < (read ? 40 : 75); i++) {
        await new Promise((done) => setTimeout(done, 600));
        if (!valid() || !canUseItem(item)) return;
        result = await command("items", poll);
      }
      if (!valid()) return;
      if (result.pending) throw Error("The viewer did not receive a reply.");
      if (action === "teleport") {
        notice(
          result.confirmed === true ? "Teleport complete." : "Teleport failed.",
        );
      } else if (!read) {
        notice(
          result.requested === true
            ? viewerLabels[action] + " requested."
            : "Item action unavailable.",
        );
      } else if (canUseItem(item)) {
        if (action === "read" && typeof result.text === "string")
          previewDocument(item, result);
        else if (action === "map" && result.location?.region)
          document.dispatchEvent(
            new CustomEvent("cypher-map-position", { detail: result.location }),
          );
        else notice("Preview unavailable.");
      }
    } catch (e) {
      if (valid()) notice(e.message);
    } finally {
      if (valid()) itemWriting = false;
    }
  }
  function nativeItemMenu(item, place) {
    const block = label("div", "", "invItemMenu");
    block.append(label("small", "Checking item…"));
    invActions.prepend(block);
    viewerInspect(item)
      .then(({ actions, approval, points }) => {
        if (!block.isConnected || !canUseItem(item)) return;
        const list = (actions || []).filter((name) =>
          Object.hasOwn(viewerLabels, name),
        );
        const buttons = [];
        for (const name of list) {
          const select =
            name === "attach" &&
            points?.length &&
            typeof createAttachmentChoice === "function"
              ? createAttachmentChoice(points)
              : null;
          if (select) buttons.push(select);
          buttons.push(
            button(
              name === "read" && item.kind === "Script"
                ? "View script"
                : viewerLabels[name],
              () => {
                const point = select?.value
                  ? points.find((p) => p.id === select.value)
                  : null;
                if (select?.value && !point) return;
                invPopup();
                void viewerAction(
                  item,
                  name,
                  approval,
                  point
                    ? {
                        id: point.id,
                        name: (point.hud ? "HUD · " : "") + point.name,
                      }
                    : null,
                );
              },
            ),
          );
        }
        if (!buttons.length) block.remove();
        else block.replaceChildren(...buttons);
        place();
      })
      .catch(() => {
        if (block.isConnected) {
          block.remove();
          place();
        }
      });
  }
  async function openDocumentOrProperties(item) {
    if (
      !["Notecard", "Script"].includes(item.kind) ||
      !canUseItem(item) ||
      itemWriting
    )
      return showProperties(item);
    try {
      const result = await viewerInspect(item);
      if (!canUseItem(item)) return;
      if (result.actions?.includes("read")) return viewerAction(item, "read");
      showProperties(item);
    } catch (e) {
      if (canUseItem(item)) notice(e.message);
    }
  }
  function positionActions(e) {
    const b = inventory.getBoundingClientRect();
    const zoom = inventory.offsetWidth ? b.width / inventory.offsetWidth : 1;
    invActions.style.left =
      Math.max(
        5,
        Math.min(
          (e.clientX - b.left) / zoom,
          inventory.clientWidth - invActions.offsetWidth - 5,
        ),
      ) + "px";
    invActions.style.top =
      Math.max(
        5,
        Math.min(
          (e.clientY - b.top) / zoom,
          inventory.clientHeight - invActions.offsetHeight - 5,
        ),
      ) + "px";
  }
  function itemActions(e, item) {
    e.preventDefault();
    invPopup(invActions);
    invActions.replaceChildren();
    function action(name, run) {
      invActions.append(
        button(name, () => {
          invPopup();
          run();
        }),
      );
    }
    if (item?.kind === "Folder") {
      action("Open", () => browse(item.folder));
      action("Open in new tab", () => addTab(item.folder, item.name));
      if (item.path) {
        action("Edit path", () => editPath(item.path));
        action("Copy path", async () => {
          try {
            await navigator.clipboard.writeText(item.path);
            notice("Folder path copied.");
          } catch {
            notice("Could not copy folder path.");
          }
        });
      }
      if (item.folder)
        action(
          pinnedFolders.has(item.folder)
            ? "Remove from Quick access"
            : "Pin to Quick access",
          () => pin(item.folder, item.name),
        );
    }
    if (item?.origin) action("Show original folder", () => showOriginal(item));
    if (e.target.closest("#invList,#invDetails")) {
      if (item?.rename) action("Rename", () => startEditor(item));
      if (item?.relocate && item.restore == null)
        action("Cut", () => cutEntry(item));
      if (clipboard && !byId("invPaste").disabled)
        action("Paste into current folder", () => confirmMove("paste", null));
      if (item?.properties) action("Properties", () => showProperties(item));
      if (
        item &&
        !item.folder &&
        status?.desktop &&
        selectedRows.size <= 1 &&
        invPage?.rows.includes(item)
      ) {
        const parentName =
          item.parentName || (!item.origin && trail.at(-1)?.name);
        const find = (field, value, match, type = "") => {
          if (!invPage?.rows.includes(item)) return;
          clearInvFilters();
          catalog = "search";
          byId("invType").value = type;
          byId("invField").value = field;
          byId("invMatch").value = match;
          invSearch.value = value;
          searchHint();
          filters(false);
          openInventory(inventoryPath, 0, false);
        };
        action("Find similar…", () => {
          invPopup(invActions);
          if (item.name?.trim() && item.name.length <= invSearch.maxLength)
            action("Similar name", () => find("name", item.name, "similar"));
          if (itemIcons[item.kind])
            action("Same type", () => find("name", "", "contains", item.kind));
          if (parentName && parentName.length <= invSearch.maxLength)
            action("Same folder name", () =>
              find("folder", parentName, "exact"),
            );
          action("Back", () => itemActions(e, item));
          positionActions(e);
          invActions.querySelector("button")?.focus();
        });
      }
      if (selectedRows.size > 1) {
        if (propertyRows().length)
          action("Properties", () => selectedProperties());
        if ([...selectedRows].every((row) => row.folder))
          action(pinSelectionTitle(), pinSelection);
      }
      if (item?.relocate && item.restore != null)
        action("Restore", () => confirmMove("restore", item));
      else if (item?.relocate && item.trash)
        action("Move to Trash", () => confirmMove("trash", item));
      if (selectedRows.size) action("Details", showDetails);
      else if (!selectedRows.size && createGrant)
        action("New folder", () => startEditor(null));
      action("Select all on page", selectPage);
      action("Invert selection", invertSelection);
      if (selectedRows.size) action("Clear selection", clearSelection);
    }
    const place = () => positionActions(e);
    if (canUseItem(item) && !itemWriting) nativeItemMenu(item, place);
    place();
    invActions.querySelector("button")?.focus();
  }
  function applySelection() {
    invList.querySelectorAll(".ctlItem").forEach((row, i) => {
      const on = selectedRows.has(invPage.rows[i]);
      row.classList.toggle("chosen", on);
      row.setAttribute("aria-selected", on);
    });
    drawInvDetails();
  }
  function pinSelectionTitle() {
    return [...selectedRows].every((r) => pinnedFolders.has(r.folder))
      ? "Remove from Quick access"
      : "Pin to Quick access";
  }
  function pinSelection() {
    if (!selectedRows.size || ![...selectedRows].every((r) => r.folder)) return;
    const remove = [...selectedRows].every((r) => pinnedFolders.has(r.folder));
    for (const row of selectedRows) {
      if (remove) pinnedFolders.delete(row.folder);
      else pinnedFolders.set(row.folder, row.name);
    }
    drawTrail();
    drawInvDetails();
  }
  function selectionMode(on) {
    byId("invSelect").setAttribute("aria-pressed", on);
    byId("invSelection").hidden = !on;
  }
  function clearSelection() {
    selectedRows.clear();
    anchor = null;
    if (invPage) applySelection();
  }
  function invertSelection() {
    if (!invPage) return;
    for (const row of invPage.rows) {
      if (selectedRows.has(row)) selectedRows.delete(row);
      else selectedRows.add(row);
    }
    anchor = null;
    applySelection();
  }
  byId("invSelect").onclick = () => selectionMode(byId("invSelection").hidden);
  byId("invSelectDone").onclick = () => selectionMode(false);
  byId("invCompare").onclick = () => selectedProperties();
  byId("invAll").onclick = selectPage;
  byId("invNone").onclick = clearSelection;
  byId("invInvert").onclick = invertSelection;
  function selectPage() {
    if (!invPage) return;
    for (const row of invPage.rows) selectedRows.add(row);
    applySelection();
  }
  function choose(item, e) {
    const additive = e.ctrlKey || e.metaKey;
    if (!additive) selectedRows.clear();
    if (e.shiftKey && anchor) {
      const i = invPage.rows.indexOf(anchor),
        j = invPage.rows.indexOf(item);
      for (const r of invPage.rows.slice(Math.min(i, j), Math.max(i, j) + 1))
        selectedRows.add(r);
    } else {
      if (additive && selectedRows.has(item)) selectedRows.delete(item);
      else selectedRows.add(item);
      anchor = item;
    }
    applySelection();
  }
  byId("invOpen").onclick = () => {
    if (picked()?.folder) browse(picked().folder);
    else if (picked()?.origin) showOriginal(picked());
  };
  function inventoryEntry(item) {
    const row = button("", (e) => {
      if (!byId("invSelection").hidden) {
        choose(item, { ctrlKey: true, shiftKey: e.shiftKey });
        return;
      }
      if (
        item.folder &&
        (!e.detail || e.pointerType === "touch" || e.detail === 2) &&
        !e.shiftKey &&
        !e.ctrlKey &&
        !e.metaKey
      )
        browse(item.folder);
      else {
        choose(item, e);
        if (
          !item.folder &&
          selectedRows.size === 1 &&
          !e.ctrlKey &&
          !e.metaKey &&
          !e.shiftKey
        )
          showDetails();
      }
    });
    row.className = "ctlItem" + (item.folder ? " invFolder" : "");
    dragEntry(row, item);
    if (item.folder) {
      dropFolder(row, item.folder, item.destination);
      row.onauxclick = (e) => {
        if (e.button === 1) {
          e.preventDefault();
          addTab(item.folder, item.name);
        }
      };
    }
    row.setAttribute("role", "option");
    const icon = label("span", "", "ctlTree");
    icon.innerHTML = itemIcons[item.kind] || itemIcons.Item;
    const name = label("span", item.name, "invName");
    if (item.worn) name.append(label("span", " (worn)", "invWorn"));
    if (item.favorite === true) {
      const star = label("span", "", "invStar");
      star.innerHTML = art["star-filled"];
      star.title = "Favorite";
      name.prepend(star);
    }
    row.append(
      icon,
      name,
      label("small", item.kind),
      label("time", acquired(item)),
    );
    if (prefs.hoverTips)
      row.title = [
        item.name,
        item.kind,
        item.location,
        acquired(item),
        item.favorite === true ? "Favorite" : "",
      ]
        .filter(Boolean)
        .join(" · ");
    if (item.properties) {
      row.ondblclick = (e) => {
        if (
          byId("invSelection").hidden &&
          !e.ctrlKey &&
          !e.metaKey &&
          !e.shiftKey
        )
          openDocumentOrProperties(item);
      };
      row.setAttribute("aria-keyshortcuts", "Alt+Enter");
    }
    row.oncontextmenu = (e) => {
      if (!selectedRows.has(item)) choose(item, {});
      itemActions(e, picked());
    };
    return row;
  }
  invList.oncontextmenu = (e) => {
    if (!e.defaultPrevented && invPage && !e.target.closest(".ctlItem")) {
      selectedRows.clear();
      anchor = null;
      applySelection();
      itemActions(e, null);
    }
  };
  invList.onclick = (e) => {
    if (e.target === invList) {
      selectedRows.clear();
      anchor = null;
      applySelection();
    }
  };
  invList.addEventListener(
    "wheel",
    (e) => {
      if (!e.ctrlKey || byId("invTileSize").disabled) return;
      e.preventDefault();
      const sizes = [96, 128, 192];
      const i = sizes.indexOf(prefs.tile) - Math.sign(e.deltaY);
      if (sizes[i]) {
        prefs.tile = sizes[i];
        syncInv();
      }
    },
    { passive: false },
  );
  invList.onkeydown = (e) => {
    if (!invPage) return;
    if (e.altKey || e.isComposing || e.defaultPrevented) return;
    const row = e.target.closest(".ctlItem");
    if (!row) return;
    const entries = [...invList.querySelectorAll(".ctlItem")];
    const i = entries.indexOf(row);
    const entry = invPage.rows[i];
    if (!entry) return;
    if (
      entry?.relocate &&
      !e.altKey &&
      !e.shiftKey &&
      !e.repeat &&
      selectedRows.size <= 1 &&
      (!picked() || picked() === entry)
    ) {
      if (
        (e.ctrlKey || e.metaKey) &&
        e.key.toLowerCase() === "x" &&
        entry.restore == null
      ) {
        e.preventDefault();
        cutEntry(entry);
        return;
      }
      if (!e.ctrlKey && !e.metaKey && e.key === "Delete" && entry.trash) {
        e.preventDefault();
        confirmMove("trash", entry);
        return;
      }
    }
    if (
      e.key === "F2" &&
      !e.ctrlKey &&
      !e.shiftKey &&
      !e.metaKey &&
      selectedRows.size <= 1 &&
      (!picked() || picked() === entry) &&
      entry.rename
    ) {
      e.preventDefault();
      startEditor(invPage.rows[i]);
      return;
    }
    if (e.ctrlKey || e.metaKey) {
      if (["ArrowUp", "ArrowDown", "Home", "End"].includes(e.key)) {
        e.preventDefault();
        const step =
          e.key === "Home"
            ? 0
            : e.key === "End"
              ? entries.length - 1
              : i + (e.key === "ArrowUp" ? -1 : 1);
        if (entries[step]) {
          entries[step].focus();
          if (e.shiftKey) choose(invPage.rows[step], e);
        }
      }
      return;
    }
    if (e.key === "Enter" && !entry.folder && byId("invSelection").hidden) {
      e.preventDefault();
      if (!e.repeat) {
        if (selectedRows.has(entry) && selectedRows.size > 1)
          selectedProperties(entry);
        else openDocumentOrProperties(entry);
      }
      return;
    }
    let target;
    if (e.key === "Home") target = 0;
    else if (e.key === "End") target = entries.length - 1;
    else if (e.key === "ArrowLeft") target = i - 1;
    else if (e.key === "ArrowRight") target = i + 1;
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      const delta = e.key === "ArrowUp" ? -1 : 1;
      let j = i + delta;
      while (entries[j] && entries[j].offsetTop === row.offsetTop) j += delta;
      if (!entries[j]) return;
      target = j;
      while (entries[j] && entries[j].offsetTop === entries[target].offsetTop) {
        if (
          Math.abs(entries[j].offsetLeft - row.offsetLeft) <
          Math.abs(entries[target].offsetLeft - row.offsetLeft)
        )
          target = j;
        j += delta;
      }
    } else if (e.key.length === 1 && e.key !== " " && !e.isComposing) {
      const now = performance.now();
      typePrefix =
        (now - lastTyped < 900 ? typePrefix : "") + e.key.toLocaleLowerCase();
      lastTyped = now;
      target = invPage.rows.findIndex((r) =>
        r.name.toLocaleLowerCase().startsWith(typePrefix),
      );
    } else return;
    e.preventDefault();
    if (entries[target]) {
      entries[target].focus();
      choose(invPage.rows[target], e);
    }
  };
  function showInventory(page, navigation = null) {
    invPage = page;
    const { rows, count, offset, limit } = page;
    if (navigation?.selection?.length) {
      const selected = new Set(navigation.selection);
      const entries = new Map();
      for (const row of page.collected || rows) {
        const key = highlight(row);
        if (selected.has(key)) entries.set(key, entries.has(key) ? null : row);
      }
      for (const row of rows) {
        const key = highlight(row);
        if (entries.get(key) !== row) continue;
        selectedRows.add(row);
        if (key === navigation.anchor) anchor = row;
      }
    }
    inventoryOffset = offset;
    drawTrail();
    const prev = byId("invPrev"),
      next = byId("invNext");
    prev.disabled = offset === 0;
    next.disabled = offset + limit >= count;
    function pageAt(at) {
      if (!page.collected) {
        openInventory(inventoryPath, at, false);
        return;
      }
      selectedRows.clear();
      anchor = null;
      invList.scrollTop = 0;
      showInventory({
        ...page,
        offset: at,
        rows: page.collected.slice(at, at + limit),
      });
    }
    prev.onclick = () => pageAt(Math.max(0, offset - limit));
    next.onclick = () => pageAt(offset + limit);
    invList.replaceChildren();
    let group;
    for (const row of rows) {
      const heading = prefs.group === "created_at" ? dateGroup(row) : row.kind;
      if (
        currentView() === "list" &&
        prefs.group !== "none" &&
        group !== heading
      ) {
        group = heading;
        invList.append(label("h3", group));
      }
      invList.append(inventoryEntry(row));
    }
    if (!rows.length)
      invList.append(
        label(
          "div",
          catalog !== "folder"
            ? "No matching originals loaded by the viewer."
            : invSearch.value ||
                byId("invCreator").value ||
                byId("invPermission").value ||
                byId("invType").value ||
                byId("invAge").value ||
                favoritesOnly()
              ? "No matches in this folder."
              : "Empty folder.",
          "ctlEmpty",
        ),
      );
    if (revealFolder) {
      const item = rows.find((r) => r.folder === revealFolder);
      if (item) {
        selectedRows.add(item);
        anchor = item;
      }
      revealFolder = null;
    }
    applySelection();
  }
  // The worker pages name matches, folders first. For a different order or
  // advanced filter, read that folder's remaining redacted pages before
  // sorting so a later page can supply the first match. Stop immediately
  // on a scope, query or window change. Never descend into other folders.
  // Folder rows arrive in pages from the session worker. Match Cypher's
  // ui/inventory/view::matches_text and smart::pattern on visible fields
  // only. Wildcards never become user-supplied regular expressions.
  function invTextFilter(text, match) {
    const phrase =
      text.length >= 2 && text.startsWith('"') && text.endsWith('"');
    const terms = text.split("+").map((s) => s.trim());
    const stem =
      match === "similar"
        ? text
            .replace(/[\s\-_.#(\[]*v?\d+(?:\.\d+)*[a-z]?[)\]]?\s*$/u, "")
            .trim() || text
        : "";
    const glob = match === "pattern" ? Array.from(text) : null;
    function wildcard(v) {
      const chars = Array.from(v);
      let i = 0,
        j = 0,
        star = -1,
        retry = 0;
      while (i < chars.length) {
        if (glob[j] === "*") {
          star = j++;
          retry = i;
        } else if (glob[j] === "?" || glob[j] === chars[i]) {
          i++;
          j++;
        } else if (star !== -1) {
          j = star + 1;
          i = ++retry;
        } else return false;
      }
      while (glob[j] === "*") j++;
      return j === glob.length;
    }
    return function matchesField(value) {
      if (!value) return false;
      const v = value.toLowerCase();
      switch (match) {
        case "literal":
          return v.includes(text);
        case "word":
          return (" " + v.replace(/\s/gu, " ") + " ").includes(
            " " + text + " ",
          );
        case "starts":
          return v.startsWith(text);
        case "ends":
          return v.endsWith(text);
        case "exact":
          return v === text;
        case "similar":
          return v.startsWith(stem);
        case "pattern":
          return wildcard(v);
        case "number":
        case "version": {
          const i = v.indexOf(text);
          if (i === -1) return false;
          const tail = v.slice(i + text.length);
          if (match === "number") return /\p{Nd}\)?\s*$/u.test(tail);
          // A version needs a real word boundary. Searching for "coat"
          // in "coatv2" does not create a boundary before its v.
          const bound = i + text.length;
          const rest = bound === 0 ? " " + v : v.slice(bound - 1);
          return /[^\p{L}\p{N}_](?:v\p{Nd}+(?:\.\p{Nd}+)*|\p{Nd}+(?:\.\p{Nd}+)+)(?![\p{L}\p{N}_])/u.test(
            rest,
          );
        }
        default:
          return phrase
            ? v.split(/\s+/u).includes(text.slice(1, -1))
            : terms.every((term) => v.includes(term));
      }
    };
  }
  function openInventory(folder, offset, refresh, navigation = null) {
    if (!scope || !visible.has("folders") || document.hidden) return;
    if (!prefs) loadInvPrefs();
    if (editor?.sending) return;
    closePath();
    invTabs.hidden = !status?.desktop;
    if (invTabs.hidden) catalog = "folder";
    for (const b of invTabs.children)
      b.setAttribute("aria-pressed", b.value === catalog);
    closeEditor();
    createGrant = null;
    const id = begin("folders");
    const oldView = currentView();
    inventoryPath = folder;
    if (oldView !== currentView()) announceInvPrefs();
    inventoryOffset = offset;
    invPage = anchor = null;
    selectedRows.clear();
    typePrefix = "";
    invPopup();
    trail = [];
    invSettings();
    drawTrail();
    drawInvDetails();
    invList.replaceChildren();
    invList.scrollTop = 0;
    byId("invBack").disabled = cursor === 0;
    byId("invForward").disabled = cursor >= folders.length - 1;
    const parent = byId("invParent");
    byId("invPrev").disabled =
      byId("invNext").disabled =
      parent.disabled =
        true;
    invState.title = "";
    invState.textContent =
      catalog === "folder" ? "Reading folder…" : "Searching loaded items…";
    const field = byId("invField").value;
    const text = invSearch.value.trim().toLowerCase();
    const type = byId("invType").value,
      match = byId("invMatch").value;
    const quick =
      match === "contains" && (text.includes("+") || text.startsWith('"'));
    const searching = !!text || match === "number" || match === "version";
    // Worker prefiltering must never discard a row which a quoted
    // term, split-field match, or wildcard could include.
    const prefilter =
      field === "name" &&
      !quick &&
      !["pattern", "similar"].includes(match) &&
      new TextEncoder().encode(text).length <= 256;
    const query = prefilter ? invSearch.value.trim() : "";
    const matchesField = invTextFilter(text, match);
    function matchesRow(row) {
      if (field === "folder") return matchesField(trail.at(-1)?.name);
      if (field === "name") return matchesField(row.name);
      const desc = row.properties?.description;
      if (field === "description") return matchesField(desc);
      if (quick && text.includes("+"))
        return matchesField(row.name + " " + (desc || ""));
      return matchesField(row.name) || matchesField(desc);
    }
    const creator = byId("invCreator").value,
      permission = byId("invPermission").value;
    const favorite = favoritesOnly(),
      age = Number(byId("invAge").value),
      cutoff = age ? since(age) : 0;
    const group = currentView() === "list" ? prefs.group : "none";
    if (catalog !== "folder") {
      const { order, reverse } = invOrder();
      const input = {
        mode: catalog,
        reveal: navigation?.reveal,
        source: navigation?.source,
        offset,
        text,
        kind: type,
        field,
        match,
        favorite,
        creator,
        permission,
        age,
        order,
        reverse,
        group,
      };
      command("items", { action: "catalog", input })
        .then((page) => {
          if (!active(id)) return;
          if (
            !page.limit ||
            page.offset !== offset ||
            !Array.isArray(page.rows)
          )
            throw new Error("Inventory changed. Select Refresh to retry.");
          if (offset && offset >= page.count) {
            openInventory(folder, 0, false);
            return;
          }
          invState.title =
            "Loaded personal originals only. Links, Library and protected folders are excluded." +
            (page.cutoff > 0
              ? " Since " + new Date(page.cutoff * 1000).toLocaleString()
              : "");
          showInventory(page, navigation);
          if (navigation?.scroll) invList.scrollTop = navigation.scroll;
          if (navigation?.reveal) {
            if (page.exact && page.rows.length === 1 && page.rows[0].locator)
              showOriginal(page.rows[0]);
            else notice("Item unavailable. Refresh Inventory.");
          }
        })
        .catch((err) => {
          if (active(id))
            invState.textContent = err.message || "Inventory unavailable.";
        });
      return;
    }
    const collect =
      !!navigation?.original ||
      !!creator ||
      !!permission ||
      !!type ||
      (searching && (!prefilter || match !== "contains")) ||
      favorite ||
      age ||
      group !== "none" ||
      prefs.order !== "name" ||
      !prefs.first ||
      prefs.reverse;
    const matches = [];
    // One worker folder fetch is shared across browsers. A second browser
    // can repeatedly displace ours and reset the worker's 22-second timeout.
    // Bound the first-page wait, not the number of completed sorted pages.
    const waits = [600, 1000, 1800, 3000, 4000, 4000, 4000, 4000];
    const busy = "Inventory is busy. Select Refresh to retry.";
    // Only the read started by this particular drop may open its review.
    // Re-sorting, closing or switching profiles invalidates the read token.
    function finishPage(page) {
      showInventory(page, navigation);
      if (navigation?.scroll) invList.scrollTop = navigation.scroll;
      if (navigation?.move && clipboard === navigation.move && active(id)) {
        if (!byId("invPaste").disabled) confirmMove("paste", null);
        else notice("This folder cannot receive that entry.");
      }
      if (navigation?.original) {
        const locator = navigation.original.locator;
        const index = locator
          ? page.rows.findIndex((item) => item.locator === locator)
          : -1;
        if (index < 0) {
          notice("The original item has changed or moved. Refresh Inventory.");
          return;
        }
        choose(page.rows[index], {});
        const row = invList.querySelectorAll(".ctlItem")[index];
        row.focus({ preventScroll: true });
        row.scrollIntoView({ block: "nearest" });
      }
    }
    let start = collect ? 0 : offset,
      polls = 0,
      retries = 0,
      expected;
    async function read() {
      if (!active(id)) return;
      try {
        const data = await command("inventory", {
          folder,
          offset: start,
          query,
          refresh,
        });
        if (!active(id)) return;
        refresh = false;
        if (data.pending) {
          // A fresh fetch mid-sort invalidates the earlier pages, even
          // when both snapshots happen to have the same row count.
          if (expected != null || polls >= waits.length)
            invState.textContent = busy;
          else id.timer = setTimeout(read, waits[polls++]);
          return;
        }
        if (data.failed)
          throw new Error(
            "Could not read this folder. Select Refresh to retry.",
          );
        if (
          start !== data.offset ||
          (expected != null && data.count !== expected) ||
          !data.limit
        )
          throw new Error("Folder changed. Select Refresh to retry.");
        expected = data.count;
        if (!trail.length) {
          createGrant = data.create_folder;
          trail = data.trail || [];
          drawTrail();
          parent.disabled = trail.length < 2;
          parent.onclick = () =>
            browse(trail.length === 2 ? null : (trail.at(-2)?.folder ?? null));
        }
        rememberTree(data, !query);
        if (!collect) {
          if (start && start >= data.count) {
            openInventory(folder, 0, false);
            return;
          }
          finishPage(data);
          return;
        }
        for (const row of data.rows) {
          if (type && row.kind !== type) continue;
          if (favorite && row.favorite !== true) continue;
          if (
            creator &&
            row.properties?.created_by_you !== (creator === "self")
          )
            continue;
          if (
            permission &&
            row.properties?.held?.[permission.replace(/^no-/, "")] !==
              !permission.startsWith("no-")
          )
            continue;
          if (age && (!dated(row) || row.created_at < cutoff)) continue;
          if (searching && !matchesRow(row)) continue;
          matches.push(row);
        }
        start += data.limit;
        if (start < data.count) {
          invState.textContent = "Reading " + start + " of " + data.count + "…";
          id.timer = setTimeout(read, 25);
          return;
        }
        const collator = new Intl.Collator(undefined, {
          numeric: true,
          sensitivity: "base",
        });
        const direction = prefs.reverse ? -1 : 1;
        matches.sort((a, b) => {
          if (prefs.first && !!a.folder !== !!b.folder)
            return a.folder ? -1 : 1;
          if (group === "kind" && a.kind !== b.kind)
            return direction * collator.compare(a.kind, b.kind);
          if (group === "created_at" || prefs.order === "created_at") {
            if (group === "created_at" && !!a.folder !== !!b.folder)
              return a.folder ? -1 : 1;
            if (dated(a) !== dated(b)) return dated(a) ? -1 : 1;
            if (dated(a) && a.created_at !== b.created_at)
              return (
                (group === "created_at" && prefs.order !== "created_at"
                  ? -1
                  : direction) *
                (a.created_at - b.created_at)
              );
          }
          if (prefs.order === "kind" && a.kind !== b.kind)
            return direction * collator.compare(a.kind, b.kind);
          return direction * collator.compare(a.name, b.name);
        });
        if (prefs.foldersByName && prefs.reverse) {
          // Keep the item's mixed-sort slot when Folders first is off.
          // Comparing pairs of folders differently would be non-transitive.
          const sorted = matches
            .filter((row) => row.folder)
            .sort((a, b) => collator.compare(a.name, b.name));
          let i = 0;
          for (let j = 0; j < matches.length; j++)
            if (matches[j].folder) matches[j] = sorted[i++];
        }
        if (navigation?.original?.locator) {
          const wanted = navigation.original.locator;
          const index = matches.findIndex((item) => item.locator === wanted);
          if (
            index >= 0 &&
            matches.findLastIndex((item) => item.locator === wanted) !== index
          )
            throw Error("This selection is ambiguous. Refresh Inventory.");
          if (index >= 0) offset = Math.floor(index / data.limit) * data.limit;
        }
        if (offset >= matches.length) offset = 0;
        finishPage({
          collected: matches,
          rows: matches.slice(offset, offset + data.limit),
          count: matches.length,
          offset,
          limit: data.limit,
        });
      } catch (e) {
        if (!active(id)) return;
        // The worker gates AIS requests to one per 200 ms. Fast back and
        // forward navigation can hit it even though no older result is used.
        if (e.message !== "Inventory is busy. Try again.")
          invState.textContent = e.message;
        else if (expected == null && retries++ < 2)
          id.timer = setTimeout(read, 250);
        else invState.textContent = busy;
      }
    }
    read();
  }

  const directory = byId("searchPanel"),
    area = byId("areaSearch"),
    exp = byId("experiences");
  // ui/search/aurora.rs uses a single search field over category chips.
  // Restrict them to categories served by the attached worker.
  directory.innerHTML = `
  <form id="findDirectory" class="ctlBar">
   <input type="search" aria-label="Search directory" name="query" autocomplete="off" maxlength="120" placeholder="Find places" required>
   <button class="primary">${art["search-filled"]}Search</button>
  </form>
  <div class="ctlTabs" id="dirTypes" role="group" aria-label="Category">
    <button value="people">${art["user-filled"]}People</button>
    <button value="places">${art["map-pin-filled"]}Places</button>
    <button value="events">${art["calendar-event-filled"]}Events</button>
    <button value="groups">${art["users-group"]}Groups</button>
    <button value="classifieds">${art["article-filled"]}Classifieds</button>
    <button value="land">${art["tag-filled"]}Land sales</button>
  </div>
  <div id="dirOptions" class="ctlBar">
    <span id="dirRatings" class="ctlBar" role="group" aria-label="Maturity">
      <label title="General"><input type="checkbox" id="dirGeneral" checked>G</label>
      <label title="Moderate"><input type="checkbox" id="dirModerate" disabled>M</label>
      <label title="Adult"><input type="checkbox" id="dirAdult" disabled>A</label>
    </span>
    <select id="dirCategory" aria-label="Directory subcategory"></select>
    <select id="dirMaturity" aria-label="Group maturity" hidden>
      <option value="13">General</option><option value="21" disabled>General and Moderate</option><option value="42" disabled>All ratings</option>
    </select>
    <select id="dirDay" aria-label="Event day" hidden>
      <option value="">Current and upcoming</option><option value="-1">Yesterday</option><option value="0">Today</option><option value="1">Tomorrow</option>
    </select>
    <select id="dirLandKind" aria-label="Land type" hidden>
      <option value="0">All land</option><option value="1">Auction</option><option value="2">Mainland</option><option value="3">Estate</option>
    </select>
  </div>
  <div id="dirTools" class="ctlBar">
    <div id="landLimits" class="ctlBar" hidden>
      <label>L$ <input type="number" id="dirMaxPrice" min="0" placeholder="Max" aria-label="Maximum price"></label>
      <label>m² <input type="number" id="dirMinArea" min="0" placeholder="Min" aria-label="Minimum area"></label>
    </div>
    <select id="dirSort" aria-label="Sort this page"></select>
    <button id="dirReverse" title="Reverse order" aria-label="Reverse order" aria-pressed="false">${art["arrows-sort"]}</button>
    <span class="ctlFill"></span>
    <span id="dirCount"></span>
  </div>
  <div class="ctlSplit">
    <div id="dirList" class="ctlList"></div>
    <section id="dirDetails" hidden></section>
  </div>
  <div class="ctlBar ctlFooter"><span role="status" id="dirState"></span><span class="ctlFill"></span><button id="dirPrev" disabled>${art["chevron-left"]}Previous</button><button id="dirNext" disabled>Next${art["chevron-right"]}</button></div>`;
  area.innerHTML = `
   <form id="findArea" class="ctlBar">
   <select name="radius" aria-label="Search radius"><option value="16">16 m</option><option value="32" selected>32 m</option><option value="64">64 m</option><option value="128">128 m</option><option value="256">256 m</option></select>
   <span class="ctlFill"></span>
   <button title="Refresh" aria-label="Refresh">${art["refresh"]}</button>
   <button id="areaMore" type="button" title="Filters" aria-label="Filters" aria-expanded="false">${art["dots"]}</button>
   <input type="search" name="query" autocomplete="off" aria-label="Object name or description" placeholder="Name or description" maxlength="100"></form>
   <div id="areaFilters" hidden>
    <label>Name<input type="search" id="areaName" autocomplete="off" maxlength="100"></label>
    <label>Description<input type="search" id="areaDescription" autocomplete="off" maxlength="100"></label>
    <label>Min. distance<input type="number" id="areaMinimum" min="0" max="256" step="1" placeholder="0 m"></label>
    <label>Minimum price (L$)<input type="number" min="0" step="1" id="areaMinPrice"></label>
    <label>Maximum price (L$)<input type="number" min="0" step="1" id="areaMaxPrice"></label>
    <label>Minimum height (m)<input type="number" step="1" id="areaLow"></label>
    <label>Maximum height (m)<input type="number" step="1" id="areaHigh"></label>
    <button id="areaClear">Reset</button>
    <div id="areaKinds"></div>
   </div>
   <div class="ctlBar areaSummary"><span>Distance</span><span class="ctlFill"></span><button id="areaRange" title="Clear distance filter"></button></div>
   <div id="areaDistances" role="group" aria-label="Filter by distance"></div>
   <div id="areaColumns" class="areaGrid">
     <button value="name">Name</button><button value="description">Description</button>
     <button id="areaSort" value="distance">Distance ↑</button><span></span>
   </div>
   <div id="areaList" class="ctlList"></div>
   <span id="areaState" role="status"></span>`;
  exp.innerHTML = `
   <div class="ctlTabs" id="expTabs" role="group" aria-label="Experience list">
    <button value="allowed">Allowed</button><button value="blocked">Blocked</button>
    <button value="admin">Admin</button><button value="contributor">Contributor</button><button value="owned">Owned</button>
   </div>
   <div class="ctlBar"><input type="search" id="expFilter" aria-label="Filter experiences" placeholder="Filter experiences">
   <button id="expRefresh" title="Refresh" aria-label="Refresh">${art["refresh"]}</button></div>
   <div id="expList" class="ctlList"></div>
   <span id="expState" role="status"></span>`;
  function chips(id, initial, onChange) {
    const group = byId(id);
    const set = (v) => {
      for (const chip of group.children)
        chip.setAttribute("aria-pressed", chip.value === v);
      return v;
    };
    group.addEventListener("click", (e) => {
      const chip = e.target.closest("button");
      if (chip && chip.getAttribute("aria-pressed") !== "true")
        onChange(set(chip.value));
    });
    return () => set(initial);
  }
  let category, experienceType;
  const defaultSearch = chips("dirTypes", "places", (type) => {
    category = type;
    changeCategory();
  });
  const defaultExperience = chips("expTabs", "allowed", (type) => {
    experienceType = type;
    byId("expFilter").value = "";
    loadExperiences(false);
  });
  const dirDetails = byId("dirDetails");
  let pendingDirectory = false,
    areaData,
    band = null,
    ascending = true;
  const directoryForm = byId("findDirectory"),
    areaForm = byId("findArea");
  const directoryQuery = directoryForm.elements.namedItem("query");

  let lastSearch = null,
    experienceResults = [];
  function resetDiscovery() {
    lastSearch = null;
    experienceResults = [];
    directoryForm.reset();
    areaForm.reset();
    byId("expFilter").value = "";
    category = defaultSearch();
    classifiedCategories = [];
    dirModerate.disabled = dirAdult.disabled = true;
    dirGeneral.checked = true;
    dirAdult.checked = dirModerate.checked = false;
    byId("dirMaturity").selectedIndex = 0;
    byId("dirMaturity").options[1].disabled = byId(
      "dirMaturity",
    ).options[2].disabled = true;
    experienceType = defaultExperience();
    for (const c of byId("dirTypes").querySelectorAll("small")) c.remove();
    clearDirectory();
    clearAreaFilters();
    areaColumn = "distance";
    ascending = true;
    byId("areaMore").setAttribute("aria-expanded", false);
    byId("areaFilters").hidden = true;
    pendingDirectory = false;
    dirDetails.hidden = true;
    areaData = null;
    band = null;
    for (const chip of byId("expTabs").children)
      chip.querySelector("span")?.remove();
    for (const id of [
      "dirList",
      "dirDetails",
      "areaRange",
      "areaDistances",
      "areaList",
      "expList",
      "dirState",
      "areaState",
      "expState",
    ])
      byId(id).replaceChildren();
    byId("dirPrev").disabled = byId("dirNext").disabled = true;
    directoryQuery.disabled = false;
    directoryQuery.required = true;
    directoryQuery.placeholder = "Find places";
  }
  function result(name, description, action, callback) {
    const row = label("div", "", "ctlResult");
    const body = label("div", "");
    body.append(label("div", name));
    if (description) body.append(label("small", description));
    row.append(body);
    if (action && callback) row.append(button(action, callback));
    return row;
  }
  function showOnMap(p) {
    if (
      !scope ||
      !validGrid(p.grid) ||
      !p.region ||
      !p.position?.every(Number.isFinite)
    )
      return;
    center = p.grid;
    // Frame the region on first open. Within an open map, target the
    // selected coordinates and keep the user's current level of detail.
    goToRegion(center, visible.has("map") ? p.position : null);
    query = "";
    search.reset();
    select({ grid: p.grid, name: p.region }, p.position);
    if (visible.has("map")) openMap();
    document.dispatchEvent(new CustomEvent("cypher-show-map"));
  }

  document.addEventListener("cypher-map-position", (e) => {
    if (e.detail?.region) showOnMap(e.detail);
  });
  function mapTeleportEvent(source, p) {
    const current = () => visible.has(source);
    if (
      !scope ||
      !current() ||
      !validGrid(p?.grid) ||
      typeof p.region !== "string" ||
      !p.region.trim() ||
      !Array.isArray(p.position) ||
      p.position.length !== 3 ||
      !p.position.every(Number.isFinite)
    )
      return;
    const destination = {
      region: p.region,
      grid: [...p.grid],
      position: [...p.position],
    };
    teleportFromMap(destination, current);
  }
  document.addEventListener("cypher-owned-teleport", (e) =>
    mapTeleportEvent("ownedLand", e.detail),
  );
  document.addEventListener("cypher-profile-teleport", (e) =>
    mapTeleportEvent("profile", e.detail),
  );
  function lookupPlace(target, preview) {
    if (!scope || !visible.has("search")) return;
    const id = begin("location");
    const info = preview || byId("dirState");
    info.textContent = "Looking up location…";
    async function check() {
      if (!active(id)) return;
      try {
        const data = await command("search", { target });
        if (!active(id)) return;
        if (data.pending) {
          id.timer = setTimeout(check, 500);
          return;
        }
        if (data.preview) {
          const d = data.preview;
          info.replaceChildren(label("p", d.description || "No description."));
          if (typeof d.open === "boolean")
            info.append(
              label(
                "p",
                d.open
                  ? d.fee > 0
                    ? "Open enrollment · L$" + d.fee
                    : "Open enrollment · Free"
                  : "Invitation only",
              ),
              label("p", d.roles + " roles"),
            );
        } else if (data.location) {
          const p = data.location;
          info.textContent = p.region + " (" + p.position.join(", ") + ")";
          if (preview) {
            if (p.description) preview.prepend(label("p", p.description));
            if (p.event) {
              const ev = p.event;
              const finish =
                ev.starts && ev.duration > 0
                  ? ev.starts + 60 * ev.duration
                  : null;
              preview.prepend(
                label(
                  "p",
                  [
                    ev.category,
                    ev.duration + " min",
                    finish ? "Ends " + directoryDates()(finish, true) : "",
                    ev.fee > 0 ? "L$" + ev.fee : "Free",
                  ]
                    .filter(Boolean)
                    .join(" · "),
                ),
              );
            }
            const facts = [];
            if (p.parcel) {
              const d = p.parcel;
              if (d.rating) facts.push(["Rating", ageRating(d.rating)]);
              if (d.area > 0) facts.push(["Area", d.area + " m²"]);
              if (d.billable > 0 && d.billable !== d.area)
                facts.push(["Billable", d.billable + " m²"]);
              if (d.auction) facts.push(["Sale", "Auction"]);
              else if (d.price > 0) {
                facts.push(["Sale price", "L$" + d.price]);
                if (d.area > 0)
                  facts.push([
                    "Price per m²",
                    "L$" + (d.price / d.area).toFixed(2),
                  ]);
              }
              if (Number.isFinite(d.traffic) && d.traffic >= 0)
                facts.push(["Traffic", String(d.traffic)]);
            }
            if (p.classified) {
              const d = p.classified,
                dates = directoryDates();
              facts.push(
                ["Category", d.category],
                ["Rating", ageRating(d.rating)],
                ["Parcel", d.place],
                ["Created", dates(d.created)],
                ["Expires", dates(d.expires)],
              );
            }
            if (facts.length) {
              const summary = label("dl", "", "dirFacts");
              for (const [key, value] of facts)
                if (value) summary.append(label("dt", key), label("dd", value));
              preview.append(summary);
            }
            const actions = label("div", "", "ctlBar dirNavigation");
            actions.append(
              button("Add waypoint", () => {
                if (!active(id)) return;
                document.dispatchEvent(
                  new CustomEvent("cypher-waypoint", {
                    detail: {
                      region: p.region,
                      grid: p.grid,
                      position: p.position,
                    },
                  }),
                );
                openTool("pathing");
              }),
              button("Teleport…", () => teleportFromMap(p, () => active(id))),
            );
            preview.append(actions);
          } else showOnMap(p);
        } else info.textContent = "Location unavailable.";
      } catch (e) {
        if (active(id)) info.textContent = e.message;
      }
    }
    check();
  }

  // ui/search.rs and ui/search/aurora.rs use the same category codes.
  // Classified categories come from the current grid, never another login.
  const placeCategories = [
    "Linden location",
    "Adult",
    "Arts and Culture",
    "Business",
    "Educational",
    "Gaming",
    "Hangout",
    "Newcomer Friendly",
    "Parks and nature",
    "Residential",
    "Shopping",
    "Stage",
    "Other",
    "Rental",
  ].map((name, index) => [index + 1, name]);
  const eventCategories = [
    [18, "Discussion"],
    [19, "Sports"],
    [30, "Live DJ"],
    [20, "Live music"],
    [22, "Commercial"],
    [23, "Nightlife/Entertainment"],
    [24, "Games/contests"],
    [25, "Pageants"],
    [26, "Education"],
    [27, "Arts and Culture"],
    [28, "Charity/support groups"],
    [29, "Miscellaneous"],
  ];
  const dirGeneral = byId("dirGeneral"),
    dirModerate = byId("dirModerate"),
    dirAdult = byId("dirAdult"),
    dirCategory = byId("dirCategory");
  let classifiedCategories = [];
  for (let d = 2; d <= 30; d++)
    byId("dirDay").append(new Option("In " + d + " days", String(d)));
  function directoryCategories() {
    const entries = {
      places: placeCategories,
      events: eventCategories,
      classifieds: classifiedCategories,
    }[category];
    dirCategory.hidden = !entries?.length;
    dirCategory.replaceChildren(
      new Option("All categories", "0"),
      ...(entries || []).map(
        ([value, name]) => new Option(name, String(value)),
      ),
    );
  }
  async function loadDirectoryOptions() {
    const key = scope;
    try {
      const info = await command("search", { input: { options: true } });
      if (key !== scope || !visible.has("search")) return;
      const maturity = byId("dirMaturity");
      dirModerate.disabled = maturity.options[1].disabled = !info.moderate;
      dirAdult.disabled = maturity.options[2].disabled = !info.adult;
      if (dirModerate.disabled) dirModerate.checked = false;
      if (dirAdult.disabled) dirAdult.checked = false;
      if (maturity.selectedOptions[0]?.disabled) maturity.selectedIndex = 0;
      if (Array.isArray(info.classifieds)) {
        classifiedCategories = info.classifieds;
        if (category === "classifieds") {
          const prior = dirCategory.value;
          directoryCategories();
          if (classifiedCategories.some(([value]) => String(value) === prior))
            dirCategory.value = prior;
        }
      }
    } catch {
      /* Default to General until this session's access is known. */
    }
  }
  function directoryFilters() {
    const day = byId("dirDay").value;
    const input = {
      general: dirGeneral.checked,
      moderate: dirModerate.checked && !dirModerate.disabled,
      adult: dirAdult.checked && !dirAdult.disabled,
      category: Number(dirCategory.value),
      maturity: Number(byId("dirMaturity").value),
      day: day === "" ? null : Number(day),
    };
    if (category === "land") {
      const limit = (id) =>
        byId(id).value === "" ? null : Math.trunc(byId(id).valueAsNumber);
      Object.assign(input, {
        maxPrice: limit("dirMaxPrice"),
        minArea: limit("dirMinArea"),
        kind: Number(byId("dirLandKind").value),
        order: dirSort.value,
        ascending:
          dirSort.value === "directory"
            ? false
            : dirReverse.getAttribute("aria-pressed") !== "true",
      });
    }
    return input;
  }
  // Keep page sorting and a narrower live filter available without issuing
  // a grid request until the next explicit search.
  const dirSort = byId("dirSort"),
    dirReverse = byId("dirReverse");
  const collate = new Intl.Collator(undefined, {
    sensitivity: "base",
    numeric: true,
  });
  let directoryRows = [],
    chosenIndex = -1;
  function clearDirectory() {
    directoryRows = [];
    chosenIndex = -1;
    byId("dirCount").textContent = "";
    directoryCategories();
    byId("dirOptions").hidden = category === "people";
    byId("dirRatings").hidden = category === "groups";
    byId("dirMaturity").hidden = category !== "groups";
    byId("dirDay").hidden = category !== "events";
    byId("dirDay").selectedIndex = 0;
    byId("dirLandKind").hidden = byId("landLimits").hidden =
      category !== "land";
    byId("dirLandKind").selectedIndex = 0;
    byId("dirMaxPrice").value = byId("dirMinArea").value = "";
    dirReverse.setAttribute("aria-pressed", false);
    dirSort.replaceChildren(
      new Option("Directory order", "directory"),
      new Option("Name", "name"),
    );
    if (category === "land")
      dirSort.append(
        new Option("Price", "price"),
        new Option("Price per m²", "unit"),
        new Option("Area", "area"),
      );
    if (category === "places") dirSort.append(new Option("Traffic", "traffic"));
    if (category === "groups") dirSort.append(new Option("Members", "members"));
    if (category === "events")
      dirSort.append(new Option("Start time", "starts"));
    if (category === "classifieds")
      dirSort.append(
        new Option("Price", "price"),
        new Option("Date created", "created"),
        new Option("Expires", "expires"),
      );
  }
  // ui/search/aurora.rs::event_when uses the viewer clock's zone for
  // both the calendar day and the time. Compare calendar days across DST.
  const ageRating = (value) =>
    ({ 13: "General", 21: "Moderate", 42: "Adult" })[value] || "";
  function directoryDates() {
    const local = byId("prefsZone")?.value === "local";
    const timeZone = local ? undefined : "America/Los_Angeles";
    const date = new Intl.DateTimeFormat(undefined, {
      timeZone,
      month: "short",
      day: "numeric",
      year: "numeric",
    });
    const calendar = new Intl.DateTimeFormat("en-US", {
      timeZone,
      year: "numeric",
      month: "numeric",
      day: "numeric",
    });
    const time = new Intl.DateTimeFormat(undefined, {
      timeZone,
      hour: "numeric",
      minute: "2-digit",
    });
    const day = (ms) => {
      const parts = Object.fromEntries(
        calendar
          .formatToParts(ms)
          .map(({ type, value }) => [type, Number(value)]),
      );
      return Date.UTC(parts.year, parts.month - 1, parts.day);
    };
    const now = day(Date.now());
    return (s, showTime = false) => {
      const ms = s * 1000;
      if (!(s > 0) || !Number.isFinite(new Date(ms).getTime())) return "";
      if (!showTime) return date.format(ms);
      const delta = (day(ms) - now) / 86400000;
      const title =
        delta === 0 ? "Today" : delta === 1 ? "Tomorrow" : date.format(ms);
      return (
        title +
        " · " +
        (window.cypherClock?.(new Date(ms)) ??
          time.format(ms) + (local ? "" : " SLT"))
      );
    };
  }
  function dirMetrics(row, index) {
    // Use native numeric metadata when present, retaining compatibility
    // with workers serving the earlier page summaries.
    const m = /^(\d+) m² · L\$(\d+)$/.exec(row.info);
    const fields = row.stats || {};
    const area = fields.area ?? (m ? Number(m[1]) : null),
      price = fields.price ?? (m ? Number(m[2]) : null);
    return {
      row,
      index,
      name: row.name,
      area,
      price,
      unit: fields.auction ? 1 : area > 0 ? price / area : null,
      members: fields.members ?? Number(/^(\d+) members$/.exec(row.info)?.[1]),
      traffic: fields.traffic ?? Number(/^Traffic (\d+)$/.exec(row.info)?.[1]),
      starts: fields.starts,
      created: fields.created,
      expires: fields.expires,
    };
  }
  function dirAction(row) {
    if (row.person)
      return button("IM", () =>
        document.dispatchEvent(
          new CustomEvent("cypher-im", {
            detail: { id: row.person, name: row.name },
          }),
        ),
      );
    if (row.target && category !== "groups")
      return button("Map", () => lookupPlace(row.target));
  }
  function showDirectory() {
    const list = byId("dirList"),
      order = dirSort.value;
    const limit = byId("dirMaxPrice").valueAsNumber,
      min = byId("dirMinArea").valueAsNumber;
    const rows = directoryRows.filter(
      (r) =>
        category !== "land" ||
        r.area === null ||
        !(r.price > limit || r.area < min),
    );
    if (order !== "directory")
      rows.sort((a, b) =>
        order === "name"
          ? collate.compare(a.name, b.name)
          : a[order] - b[order] || a.index - b.index,
      );
    if (dirReverse.getAttribute("aria-pressed") === "true") rows.reverse();
    byId("dirCount").textContent = directoryRows.length
      ? rows.length +
        (rows.length === directoryRows.length
          ? ""
          : " of " + directoryRows.length) +
        " on page"
      : "";
    const dates = directoryDates();
    const current = rows.some((r) => r.index === chosenIndex);
    if (!current) {
      cancel("location");
      chosenIndex = -1;
      dirDetails.hidden = true;
      dirDetails.replaceChildren();
    }
    list.replaceChildren(
      ...rows.map(({ row, index, unit }) => {
        const fields = row.stats || {};
        const summary = [
          fields.starts ? dates(fields.starts, true) : row.info,
          ageRating(fields.rating),
          fields.auction
            ? "Auction"
            : fields.sale && category === "places"
              ? "For sale"
              : "",
          category === "land" && !fields.auction && unit !== null
            ? "L$" + unit.toFixed(2) + "/m²"
            : "",
        ]
          .filter(Boolean)
          .join(" · ");
        const el = result(row.name, summary);
        const action = dirAction(row);
        if (action) el.append(action);
        const body = el.firstChild;
        body.tabIndex = 0;
        body.setAttribute("role", "button");
        el.classList.toggle("chosen", index === chosenIndex);
        function open() {
          if (chosenIndex === index) return;
          chosenIndex = index;
          cancel("location");
          list.querySelector(".chosen")?.classList.remove("chosen");
          el.classList.add("chosen");
          dirDetails.hidden = false;
          dirDetails.scrollTop = 0;
          const heading = label("div", "", "dirHeading");
          heading.append(label("h3", row.name));
          if (action) heading.append(dirAction(row));
          dirDetails.replaceChildren(heading, label("p", summary));
          if (row.target) {
            const preview = label("div", "", "dirPreview");
            dirDetails.append(preview);
            lookupPlace(row.target, preview);
          }
        }
        body.onclick = open;
        body.onkeydown = (e) => {
          if (["Enter", " "].includes(e.key)) {
            e.preventDefault();
            open();
          }
          const next =
            e.key === "Home"
              ? list.firstElementChild
              : e.key === "End"
                ? list.lastElementChild
                : e.key === "ArrowDown"
                  ? el.nextElementSibling
                  : e.key === "ArrowUp"
                    ? el.previousElementSibling
                    : null;
          if (next) {
            e.preventDefault();
            next.firstChild.focus();
            next.firstChild.click();
          }
        };
        return el;
      }),
    );
    if (!current && rows.length) list.firstChild.firstChild.click();
    if (directoryRows.length && !rows.length)
      list.append(label("div", "No matches on this page.", "ctlEmpty"));
  }
  dirSort.onchange = showDirectory;
  dirReverse.onclick = () => {
    dirReverse.setAttribute(
      "aria-pressed",
      dirReverse.getAttribute("aria-pressed") !== "true",
    );
    showDirectory();
  };
  byId("dirMaxPrice").oninput = byId("dirMinArea").oninput = showDirectory;
  directoryQuery.addEventListener("keydown", (e) => {
    if (e.key !== "ArrowDown" || e.isComposing) return;
    const first = byId("dirList").querySelector('[role="button"]');
    if (first) {
      e.preventDefault();
      first.focus();
      first.click();
    }
  });
  directoryQuery.addEventListener("input", () => {
    for (const chip of byId("dirTypes").querySelectorAll("small"))
      chip.remove();
  });
  function runDirectory(offset) {
    if (!scope || !visible.has("search") || document.hidden) return;
    const id = begin("search");
    cancel("location");
    const list = byId("dirList"),
      info = byId("dirState"),
      prev = byId("dirPrev"),
      next = byId("dirNext");
    pendingDirectory = true;
    dirDetails.hidden = true;
    dirDetails.replaceChildren();
    lastSearch = {
      category,
      query: directoryQuery.value.trim(),
      offset,
      input: directoryFilters(),
    };
    let refresh = true,
      attempt = 0;
    chosenIndex = -1;
    directoryRows = [];
    byId("dirCount").textContent = "";
    list.replaceChildren();
    prev.disabled = next.disabled = true;
    info.textContent = "Searching…";
    async function check() {
      if (!active(id)) return;
      try {
        const data = await command("search", { ...lastSearch, refresh });
        if (!active(id)) return;
        refresh = false;
        if (data.ticket) lastSearch.input.ticket = data.ticket;
        directoryRows = data.rows.map(dirMetrics);
        pendingDirectory = data.pending;
        const activeChip = byId("dirTypes").querySelector(
          '[aria-pressed="true"]',
        );
        activeChip.querySelector("small")?.remove();
        if (!data.error && (!data.pending || data.rows.length)) {
          activeChip.append(
            label(
              "small",
              String(offset + data.rows.length) + (data.next ? "+" : ""),
            ),
          );
        }
        showDirectory();
        info.textContent =
          data.error ||
          (data.rows.length
            ? offset + 1 + "–" + (offset + data.rows.length)
            : data.pending
              ? "Searching…"
              : "No matches.");
        prev.disabled = offset === 0;
        next.disabled = !data.next || offset >= 10000;
        if (data.pending && attempt++ < 18) id.timer = setTimeout(check, 480);
      } catch (e) {
        if (active(id)) {
          pendingDirectory = false;
          info.textContent = e.message;
        }
      }
    }
    check();
  }
  directoryForm.onsubmit = (e) => {
    e.preventDefault();
    runDirectory(0);
  };
  byId("dirPrev").onclick = () =>
    runDirectory(Math.max(0, lastSearch.offset - 100));
  byId("dirNext").onclick = () => runDirectory(lastSearch.offset + 100);
  function changeCategory() {
    cancel("search");
    pendingDirectory = false;
    dirDetails.hidden = true;
    dirDetails.replaceChildren();
    const type = category;
    clearDirectory();
    directoryQuery.required = !(type === "land" || type === "events");
    directoryQuery.disabled = type === "land";
    directoryQuery.placeholder =
      type === "land" ? "All listings" : "Find " + type;
    byId("dirList").replaceChildren();
    byId("dirState").textContent = "";
    byId("dirPrev").disabled = byId("dirNext").disabled = true;
    if (type === "land") directoryQuery.value = "";
    else directoryQuery.focus();
    if (directoryQuery.value.trim().length >= 3)
      begin("search").timer = setTimeout(() => runDirectory(0), 500);
  }
  // As in ui/area_search/wide.rs, the chart and rows use the same
  // observations. A distance selection only filters the current results.
  const areaKinds = {
    mine: "Mine",
    sale: "For sale",
    scripted: "Scripted",
    physical: "Physical",
    phantom: "Phantom",
    temporary: "Temporary",
  };
  const areaClickActions = {
    0: "Touch",
    1: "Sit",
    2: "Buy",
    3: "Pay",
    4: "Open",
    7: "Zoom",
    9: "Ignore",
    8: "None",
  };
  const kindFilters = Object.entries({
    ...areaKinds,
    click: "Click action",
  }).map(([key, title]) => {
    const wrapper = label("label", title);
    const select = document.createElement("select");
    select.setAttribute("aria-label", title);
    select.add(new Option("Any", ""));
    for (const [value, caption] of Object.entries(
      key === "click" ? areaClickActions : { yes: "Yes", no: "No" },
    ))
      select.add(new Option(caption, value));
    select.name = key;
    wrapper.append(select);
    byId("areaKinds").append(wrapper);
    return select;
  });
  let areaColumn = "distance";
  function clearAreaFilters() {
    for (const el of kindFilters) el.value = "";
    for (const id of [
      "areaName",
      "areaDescription",
      "areaMinimum",
      "areaMinPrice",
      "areaMaxPrice",
      "areaLow",
      "areaHigh",
    ])
      byId(id).value = "";
    band = null;
  }
  byId("areaMore").onclick = (e) => {
    const f = byId("areaFilters");
    f.hidden = !f.hidden;
    e.currentTarget.setAttribute("aria-expanded", !f.hidden);
  };
  byId("areaFilters").oninput = () => {
    band = null;
    showArea();
  };
  byId("areaClear").onclick = () => {
    clearAreaFilters();
    if (areaForm.elements.query.value) {
      areaForm.elements.query.value = "";
      loadArea(false);
    } else showArea();
  };
  byId("areaRange").onclick = () => {
    band = null;
    showArea();
  };
  byId("areaColumns").onclick = (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    ascending = areaColumn === b.value ? !ascending : true;
    areaColumn = b.value;
    showArea();
  };
  const areaMenu = label("div", "", "ctlGlass");
  areaMenu.id = "areaContext";
  areaMenu.hidden = true;
  area.append(areaMenu);
  let areaAnchor;
  function closeAreaMenu(focus = false) {
    areaMenu.hidden = true;
    areaMenu.replaceChildren();
    if (focus && areaAnchor?.isConnected) areaAnchor.focus();
    areaAnchor = null;
  }
  document.addEventListener(
    "pointerdown",
    (e) => {
      if (!areaMenu.hidden && !areaMenu.contains(e.target)) closeAreaMenu();
    },
    true,
  );
  area.addEventListener("keydown", (e) => {
    if (areaMenu.hidden) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeAreaMenu(true);
    }
    if (["ArrowUp", "ArrowDown", "Home", "End"].includes(e.key)) {
      e.preventDefault();
      e.stopPropagation();
      const buttons = [...areaMenu.querySelectorAll("button")];
      const index = buttons.indexOf(document.activeElement);
      const next =
        e.key === "Home"
          ? 0
          : e.key === "End"
            ? buttons.length - 1
            : (index + (e.key === "ArrowDown" ? 1 : -1) + buttons.length) %
              buttons.length;
      buttons[next]?.focus();
    }
  });
  function areaContext(e, row, r, data, pick) {
    e.preventDefault();
    if (!visible.has("area") || areaData !== data) return;
    closeAreaMenu();
    areaAnchor = row;
    const place = {
      region: data.region,
      grid: data.grid,
      position: r.position,
    };
    const current = () => areaData === data && visible.has("area");
    const add = (text, action) =>
      areaMenu.append(
        button(text, () => {
          closeAreaMenu(true);
          if (current()) action();
        }),
      );
    areaMenu.append(label("strong", r.name || "Untitled"));
    if (r.price != null)
      areaMenu.append(label("small", "For sale · L$" + r.price));
    if (status?.desktop && r.target) {
      add("Zoom", async () => {
        try {
          const answer = await command("build", {
            action: "area",
            target: r.target,
            input: { zoom: true },
          });
          if (current() && !answer.focused)
            notice("Couldn't focus this object.");
        } catch (err) {
          if (current()) notice(err.message);
        }
      });
      add("Inspect", () => pick("general"));
      add("Edit…", () => pick("transform"));
    }
    if (data.region && validGrid(data.grid) && r.position?.length === 3) {
      add("Show on map", () => showOnMap(place));
      add("Track location", () =>
        select({ grid: place.grid, name: place.region }, place.position),
      );
      add("Add waypoint", () => {
        document.dispatchEvent(
          new CustomEvent("cypher-waypoint", { detail: place }),
        );
        openTool("pathing");
      });
      add("Teleport…", () => teleportFromMap(place, current));
    }
    add("Filter my objects", () => {
      kindFilters.find((el) => el.name === "mine").value = "yes";
      band = null;
      showArea();
    });
    areaMenu.hidden = false;
    const rect = area.getBoundingClientRect();
    const zoom = rect.width / Math.max(1, area.offsetWidth);
    const anchor = row.getBoundingClientRect();
    const x = ((e.clientX || anchor.left + 12) - rect.left) / zoom;
    const y = ((e.clientY || anchor.top + 8) - rect.top) / zoom;
    areaMenu.style.left =
      Math.max(4, Math.min(x, area.clientWidth - areaMenu.offsetWidth - 4)) +
      "px";
    areaMenu.style.top =
      Math.max(4, Math.min(y, area.clientHeight - areaMenu.offsetHeight - 4)) +
      "px";
    areaMenu.querySelector("button")?.focus();
  }
  function showArea() {
    if (!areaData) return;
    closeAreaMenu();
    const data = areaData;
    // Cypher Area Search model::BANDS, clipped to the requested radius.
    const radius = Number(areaForm.elements.namedItem("radius").value);
    const bounds = [0, 10, 32, 64, 128].filter((d) => d < radius);
    const index = (r) => bounds.findLastIndex((d) => r.distance >= d);
    const bins = Array(bounds.length).fill(0);
    const name = byId("areaName").value.trim().toLowerCase();
    const desc = byId("areaDescription").value.trim().toLowerCase();
    const min = Number(byId("areaMinimum").value);
    const kinds = kindFilters.filter((el) => el.value !== "");
    const [low, high, from, to] = [
      "areaLow",
      "areaHigh",
      "areaMinPrice",
      "areaMaxPrice",
    ].map((id) => byId(id).valueAsNumber);
    const prices = Number.isFinite(from) || Number.isFinite(to);
    const heights = Number.isFinite(low) || Number.isFinite(high);
    function matches(row) {
      return kinds.every((el) => {
        if (el.name === "click") return row.click === Number(el.value);
        const state = el.name === "sale" ? row.price != null : row[el.name];
        return state === (el.value === "yes");
      });
    }
    const filtered = data.rows.filter(
      (r) =>
        r.distance >= min &&
        (!prices || (r.price != null && !(r.price < from || r.price > to))) &&
        (!heights ||
          (r.position && !(r.position[2] < low || r.position[2] > high))) &&
        matches(r) &&
        (!name || (r.name || "").toLowerCase().includes(name)) &&
        (!desc || (r.description || "").toLowerCase().includes(desc)),
    );
    for (const r of filtered) bins[index(r)]++;
    const peak = Math.max(1, ...bins);
    const range = (i) => bounds[i] + "–" + (bounds[i + 1] ?? radius) + " m";
    byId("areaDistances").replaceChildren(
      ...bins.map((count, i) => {
        const b = button("", () => {
          band = band === i ? null : i;
          showArea();
          byId("areaDistances").children[i].focus();
        });
        const bar = label("span", "");
        bar.style.height = (100 * count) / peak + "%";
        b.append(bar);
        b.title = range(i) + " · " + count;
        b.setAttribute("aria-label", b.title);
        b.setAttribute("aria-pressed", band === i);
        b.disabled = !count && band !== i;
        return b;
      }),
    );
    const rows = filtered.filter((r) => band === null || index(r) === band);
    rows.sort(
      (a, b) =>
        (ascending ? 1 : -1) *
        (areaColumn === "distance"
          ? a.distance - b.distance
          : collate.compare(a[areaColumn] || "", b[areaColumn] || "")),
    );
    for (const b of byId("areaColumns").querySelectorAll("button")) {
      b.textContent =
        b.value[0].toUpperCase() +
        b.value.slice(1) +
        (b.value === areaColumn ? (ascending ? " ↑" : " ↓") : "");
    }
    byId("areaRange").disabled = band === null;
    byId("areaMore").setAttribute(
      "aria-pressed",
      !!(min || desc || name || kinds.length || heights || prices),
    );
    byId("areaRange").textContent =
      band === null ? "0–" + radius + " m" : range(band) + " · " + rows.length;
    byId("areaList").replaceChildren(
      ...rows.map((r) => {
        const row = label("div", "", "areaGrid ctlResult");
        row.title = [
          r.name,
          r.description,
          r.position?.map(Math.round).join(", "),
          ...Object.keys(areaKinds)
            .filter((k) => r[k] === true)
            .map((k) => areaKinds[k]),
          r.price != null ? "L$" + r.price : "",
          areaClickActions[r.click],
        ]
          .filter(Boolean)
          .join(" · ");
        row.append(
          label("span", r.name || "Untitled"),
          label("span", r.description || ""),
          label("span", r.distance + " m", "ctlDistance"),
        );
        const actions = label("div", "", "areaActions");
        if (data.region)
          actions.append(
            button("Map", () =>
              showOnMap({ ...r, grid: data.grid, region: data.region }),
            ),
          );
        const pick = (tab) => {
          if (
            !visible.has("area") ||
            areaData !== data ||
            !r.target ||
            !status?.desktop
          )
            return;
          openTool("build");
          document.dispatchEvent(
            new CustomEvent("cypher-build-pick", {
              detail: { area: r.target, tab },
            }),
          );
        };
        row.tabIndex = 0;
        row.oncontextmenu = (e) => areaContext(e, row, r, data, pick);
        row.onkeydown = (e) => {
          if (e.target !== row) return;
          if (e.key === "Enter") {
            e.preventDefault();
            pick("general");
          } else if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10"))
            row.oncontextmenu(e);
        };
        if (status?.desktop && r.target) {
          actions.append(button("Inspect", () => pick("general")));
          row.ondblclick = (e) => {
            if (!e.target.closest("button")) pick("general");
          };
        }
        const more = button("", row.oncontextmenu);
        more.innerHTML = art.dots;
        more.title = "Object actions";
        more.setAttribute("aria-label", "Object actions");
        actions.append(more);
        row.append(actions);
        return row;
      }),
    );
    areaStatus();
  }

  function areaStatus() {
    const data = areaData;
    if (!data) return;
    const n = byId("areaList").childElementCount;
    byId("areaState").textContent =
      n +
      (n === 1 ? " match · " : " matches · ") +
      data.read +
      " of " +
      Math.min(256, data.total) +
      (data.total === 1 ? " object read" : " objects read") +
      (data.total > 256 ? " · nearest 256" : "") +
      (data.more ? "…" : "");
  }
  function loadArea(refresh) {
    band = null;
    areaData = null;
    byId("areaDistances").replaceChildren();
    byId("areaRange").textContent = "";
    if (!visible.has("area") || !scope || document.hidden) return;
    const id = begin("area");
    let attempt = 0;
    const list = byId("areaList"),
      info = byId("areaState");
    list.replaceChildren();
    info.textContent = "Reading nearby objects…";
    async function check() {
      if (!active(id)) return;
      try {
        if (!areaMenu.hidden) {
          id.timer = setTimeout(check, 500);
          return;
        }
        const data = await command("area", {
          query: areaForm.elements.namedItem("query").value,
          radius: Number(areaForm.elements.namedItem("radius").value),
          refresh,
        });
        if (!active(id)) return;
        refresh = false;
        const more = data.pending && attempt++ < 36;
        areaData = { ...data, more };
        showArea();
        if (more) id.timer = setTimeout(check, 720);
      } catch (e) {
        if (active(id)) info.textContent = e.message;
      }
    }
    check();
  }
  areaForm.onsubmit = (e) => {
    e.preventDefault();
    loadArea(true);
  };
  areaForm.elements.namedItem("query").oninput = () => {
    begin("area").timer = setTimeout(() => loadArea(false), 250);
  };
  areaForm.elements.namedItem("radius").onchange = () => loadArea(false);
  function showExperiences() {
    const filter = byId("expFilter").value.trim().toLowerCase();
    const rows = experienceResults.filter(
      (row) =>
        !filter ||
        row.name.toLowerCase().includes(filter) ||
        row.description.toLowerCase().includes(filter),
    );
    byId("expList").replaceChildren(
      ...rows.map((r) =>
        result(
          r.invalid ? "Details unavailable" : r.name,
          [r.grid ? "Grid-wide" : "", r.description]
            .filter(Boolean)
            .join(" · "),
        ),
      ),
    );
  }
  function loadExperiences(refresh) {
    if (!visible.has("experiences") || !scope || document.hidden) return;
    const id = begin("experiences");
    const info = byId("expState");
    let attempt = 0;
    experienceResults = [];
    showExperiences();
    info.textContent = "Reading experiences…";
    async function check() {
      if (!active(id)) return;
      try {
        const data = await command("experiences", {
          category: experienceType,
          refresh,
        });
        if (!active(id)) return;
        refresh = false;
        experienceResults = data.rows;
        const tab = byId("expTabs").querySelector("[aria-pressed=true]");
        tab.querySelector("span")?.remove();
        if (!data.unavailable && Number.isInteger(data.total))
          tab.append(label("span", " (" + data.total + ")"));
        showExperiences();
        const more = data.pending && attempt++ < 32;
        info.textContent = data.unavailable
          ? more
            ? "Reading experiences…"
            : "The grid did not return this list."
          : data.total
            ? data.rows.length +
              " of " +
              data.total +
              (data.total === 1 ? " experience" : " experiences") +
              (more ? "…" : "")
            : "This list is empty.";
        if (more) id.timer = setTimeout(check, 650);
      } catch (e) {
        if (active(id)) info.textContent = e.message;
      }
    }
    check();
  }

  byId("expRefresh").onclick = () => loadExperiences(true);
  byId("expFilter").oninput = showExperiences;

  return { update };
}
