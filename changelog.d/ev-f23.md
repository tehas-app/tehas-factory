### Changes

- When the connection broke while a write was being sent for the first time, the factory could record the write as not sent although a part of it had left. It could then send the write again, or tell you that it was safe to, without looking first. Such a write is now recorded as maybe sent.
