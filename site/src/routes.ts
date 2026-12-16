import HomePage from "./pages/HomePage.vue";
import SongPage from "./pages/SongPage.vue";

export default [
  { path: "/", component: HomePage },
  {
    path: "/song/:uid/",
    component: SongPage,
    props: (route: { params: { uid?: string } }) => ({ uid: route.params.uid ?? "" }),
  },
];
