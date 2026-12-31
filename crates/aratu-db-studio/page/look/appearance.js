// Runs before anything is drawn, so that the page does not begin in the other colors.
document.documentElement.dataset.appearance = localStorage.getItem('appearance') ?? '';
