import { Resend } from "resend";

const resend = new Resend(process.env.RESEND_API_KEY);

export async function sendReceiptEmail(to: string, planName: string) {
  return resend.emails.send({
    from: process.env.EMAIL_FROM!,
    to,
    subject: `You're on Mealplot ${planName}`,
    html: `<p>Thanks for subscribing to Mealplot ${planName}. Your weekly plans start Monday.</p>`,
  });
}
