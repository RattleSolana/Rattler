# Requirements

Written as the customer wrote them, before any design. `spec.md` answers
to this.

> We want to auction a lot of our tokens on Solana, an ordinary SPL token
> (one lot per auction: say 1,000 tokens), and take bids in SOL. Anyone
> can bid until the auction ends at a set time; each bid has to beat the
> highest one by at least a minimum step, and nothing sells below our
> reserve price. If someone bids in the last few minutes, the end should
> move back a little so nobody can snipe it at the last second. Bidders
> who've been outbid get their SOL back whenever they want to collect it;
> we don't want to have to send it to them. When the auction is over we
> settle it: the winner gets the tokens and we get their SOL. If nobody
> bid, we get our tokens back. Afterwards nothing should be left lying
> around: the accounts the auction used should be closed and their rent
> given back to whoever paid it.
