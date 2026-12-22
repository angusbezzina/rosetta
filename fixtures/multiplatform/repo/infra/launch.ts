type Role = "outbox" | "push";
function plan(kind: Role) {
  return {
    image: IMAGE,
    args: [kind],
  };
}
