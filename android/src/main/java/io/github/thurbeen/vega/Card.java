package io.github.thurbeen.vega;

import java.util.ArrayList;
import java.util.List;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

final class Card {
    private static final int MOST_CARDS = 50;
    private static final int LONGEST_ID = 300;
    private static final int LONGEST_WORDS = 200;

    final String id;
    final String who;
    final String asks;

    private Card(JSONObject told) throws JSONException {
        id = plain(told.getString("id"), LONGEST_ID);
        who = plain(told.getString("who"), LONGEST_WORDS);
        asks = plain(told.getString("asks"), LONGEST_WORDS);
    }

    static List<Card> allIn(String said) throws JSONException {
        JSONArray told = new JSONObject(said).getJSONArray("cards");
        List<Card> cards = new ArrayList<>();
        for (int at = 0; at < Math.min(told.length(), MOST_CARDS); at++) {
            cards.add(new Card(told.getJSONObject(at)));
        }
        return cards;
    }

    private static String plain(String text, int longest) {
        String words = text.replaceAll("\\p{C}+", " ");
        return words.length() > longest ? words.substring(0, longest) : words;
    }
}
