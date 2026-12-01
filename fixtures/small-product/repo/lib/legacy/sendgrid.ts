// Old mailer from before the move to Resend. Nothing imports this any more.
import sgMail from "@sendgrid/mail";

sgMail.setApiKey(process.env.SENDGRID_API_KEY ?? "");

export async function sendWelcome(to: string) {
  await sgMail.send({
    to,
    from: "hello@example.com",
    subject: "Welcome to Mealplot",
    text: "Thanks for signing up.",
  });
}
